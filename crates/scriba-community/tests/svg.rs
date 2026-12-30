//! O SVG de um plugin: o que passa sai escrito pelo Scriba, e o resto é
//! recusado.

use resvg::tiny_skia::Pixmap;
use resvg::usvg::{Options, Tree};
use scriba_community::svg::{Drawing, Refused, rewrite};

const XMLNS: &str = "http://www.w3.org/2000/svg";

fn svg(inside: &str) -> String {
    format!("<svg xmlns='{XMLNS}' width='100' height='50'>{inside}</svg>")
}

fn drawn(inside: &str) -> Result<Drawing, Refused> {
    rewrite(&svg(inside))
}

fn refused(inside: &str) -> Refused {
    drawn(inside).unwrap_err()
}

#[test]
fn shapes_paths_text_and_groups_pass_and_are_painted() {
    let drawing = drawn(
        "<!-- some --><title>some</title><g transform='translate(10 5)' fill='red'>\
         <rect width='20px' height='10' rx='2'/><circle cx='5' cy='5' r='3'/>\
         <ellipse cx='5' cy='5' rx='3' ry='2'/><line x2='9' y2='9' stroke='#00f'/>\
         <polyline points='0,0 5,5 9,0'/><polygon points='0 0 5 5 9 0'/>\
         <path d='M0 0h4v4z' stroke-dasharray='2 1' stroke='rgb(1, 2, 3)'/></g>\
         <text x='4' y='9' font-family='Inter, sans-serif' text-anchor='middle'>\
         a &lt; b &amp; <tspan font-weight='700'>c</tspan></text>",
    )
    .unwrap();
    assert_eq!((drawing.width, drawing.height), (100., 50.));
    assert!(!drawing.svg.contains("some"), "{}", drawing.svg);
    assert!(
        drawing
            .svg
            .contains("a &lt; b &amp; <tspan font-weight=\"700\">c</tspan>"),
        "{}",
        drawing.svg
    );
    let tree = Tree::from_str(&drawing.svg, &Options::default()).unwrap();
    let mut pixels = Pixmap::new(100, 50).unwrap();
    resvg::render(&tree, Default::default(), &mut pixels.as_mut());
    let red = pixels.pixel(20, 12).unwrap();
    assert_eq!((red.red(), red.green()), (255, 0));
    // Escrito de novo, o resultado é o mesmo.
    assert_eq!(rewrite(&drawing.svg).unwrap().svg, drawing.svg);
}

#[test]
fn what_opens_files_runs_or_multiplies_memory_is_refused_by_name() {
    for element in [
        "mask",
        "filter",
        "pattern",
        "clipPath",
        "image",
        "style",
        "script",
        "use",
        "defs",
        "a",
        "foreignObject",
        "animate",
        "svg",
        "linearGradient",
    ] {
        assert_eq!(
            refused(&format!("<g><{element}/></g>")),
            Refused::Element(element.into())
        );
    }
    for attribute in ["style", "mask", "filter", "clip-path", "onclick", "href"] {
        assert_eq!(
            refused(&format!("<rect {attribute}='x'/>")),
            Refused::Attribute(attribute.into())
        );
    }
    let linked = "<g xmlns:xlink='http://www.w3.org/1999/xlink'><rect xlink:href='#a'/></g>";
    assert_eq!(refused(linked), Refused::Attribute("href".into()));
    let foreign = "<g xmlns:h='http://www.w3.org/1999/xhtml'><h:text>x</h:text></g>";
    assert_eq!(refused(foreign), Refused::Element("text".into()));
}

#[test]
fn a_value_that_is_not_what_the_attribute_holds_is_refused() {
    for (attribute, value) in [
        ("fill", "url(#a)"),
        ("fill", "url(https://mal.example/a)"),
        ("stroke", "currentColor"),
        ("width", "1e999"),
        ("width", "50%"),
        ("d", "M0 0 L&quot;"),
        ("d", "oi"),
        ("transform", "scale(1e40)"),
        ("transform", "oi"),
        ("points", "0 0 &lt;"),
        ("text-anchor", "a;b"),
        ("font-family", "&lt;/style>"),
        ("opacity", "x"),
    ] {
        assert_eq!(
            refused(&format!("<path {attribute}='{value}'/>")),
            Refused::Value(attribute.into()),
            "{value}"
        );
    }
}

#[test]
fn names_and_notes_for_the_reader_are_left_out() {
    let drawing = drawn("<rect id='a' class='b' data-x='c' aria-label='d' role='img'/>").unwrap();
    assert!(drawing.svg.contains("<rect/>"), "{}", drawing.svg);
}

/// O problema conhecido da 0.2.9: dezenas de camadas, uma dentro da outra, cada
/// uma do tamanho do desenho.
#[test]
fn the_drawing_that_closed_the_app_is_refused() {
    let nested = |levels: usize| {
        let (open, close) = ("<g opacity='.9'>".repeat(levels), "</g>".repeat(levels));
        drawn(&format!("{open}<rect width='100' height='50'/>{close}"))
    };
    assert!(nested(4).is_ok());
    assert_eq!(nested(5).unwrap_err(), Refused::Layers);
    assert_eq!(nested(60).unwrap_err(), Refused::Layers);
    // Lado a lado cada camada sai antes da outra.
    assert!(drawn(&"<rect opacity='.5'/>".repeat(100)).is_ok());
    let deep = format!("{}{}", "<g>".repeat(5_000), "</g>".repeat(5_000));
    assert_eq!(refused(&deep), Refused::TooLarge);
}

#[test]
fn a_drawing_has_a_limit_of_nodes_letters_pixels_and_dashes() {
    assert_eq!(refused(&"<g/>".repeat(20_000)), Refused::TooLarge);
    let long = format!("<path d='M0 0{}'/>", " ".repeat(300 * 1024));
    assert_eq!(refused(&long), Refused::TooLarge);
    let dashed = format!(
        "<g stroke-dasharray='1 1'>{}</g>",
        "<path d='M0 0h9'/>".repeat(600)
    );
    assert_eq!(refused(&dashed), Refused::TooLarge);
    for size in ["width='5000' height='10'", "width='3000' height='3000'"] {
        let large = format!("<svg xmlns='{XMLNS}' {size}/>");
        assert_eq!(rewrite(&large).unwrap_err(), Refused::TooLarge, "{size}");
    }
}

#[test]
fn the_size_comes_from_the_numbers_or_from_the_view_box() {
    let size = |attributes: &str| {
        rewrite(&format!("<svg xmlns='{XMLNS}' {attributes}/>")).map(|it| (it.width, it.height))
    };
    assert_eq!(size("width='30' height='20px'"), Ok((30., 20.)));
    assert_eq!(size("viewBox='0 0 40 10'"), Ok((40., 10.)));
    let relative = "width='100%' height='100%' viewBox='0 0 40 10'";
    assert_eq!(size(relative), Ok((40., 10.)));
    assert_eq!(size("width='80' viewBox='0 0 40 10'"), Ok((80., 20.)));
    assert_eq!(size("height='20' viewBox='0 0 40 10'"), Ok((80., 20.)));
    assert_eq!(size(""), Err(Refused::NoSize));
    assert_eq!(size("width='0' height='5'"), Err(Refused::NoSize));
}

#[test]
fn what_is_not_an_svg_is_refused() {
    for text in ["", "oi", "<html/>", "<svg/>", "<svg xmlns='x'/>"] {
        assert!(matches!(rewrite(text), Err(Refused::NotSvg(_))), "{text}");
    }
    let entity = format!(
        "<!DOCTYPE svg [<!ENTITY e 'x'>]>{}",
        svg("<text>&e;</text>")
    );
    assert!(matches!(rewrite(&entity), Err(Refused::NotSvg(_))));
}
