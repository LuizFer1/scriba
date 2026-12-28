//! As pontas das setas (`getArrowheadPoints` e `getArrowheadShapes`): a direção
//! sai da curva já tremida do risco. Falta o `getArrowheadSizeBeyondLastSegment`:
//! numa seta de três pontos ou mais com o último trecho curto, a ponta sai menor
//! que no Excalidraw.

use serde_json::Value;

use super::colors::color;
use super::rough::{self, Op, Part, Path, Point, Style};
use super::shapes::{self, Ink};
use super::{Context, rotate};
use crate::scene::Element;

/// O desenho de uma parte de ponta. Uma ponta composta tem mais de uma.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Head {
    Arrow,
    Bar,
    Circle {
        filled: bool,
    },
    Triangle {
        filled: bool,
    },
    Diamond {
        filled: bool,
    },
    /// Um traço atravessado: o "um" das cardinalidades.
    One,
    /// O pé de galinha: o "muitos".
    Many,
}

/// Uma parte, a quantos tamanhos dela ficar antes da ponta, e a escala do
/// círculo.
struct Piece {
    head: Head,
    back: f64,
    scale: f64,
}

fn piece(head: Head, back: f64) -> Piece {
    Piece {
        head,
        back,
        scale: 1.,
    }
}

fn pieces(name: &str) -> Vec<Piece> {
    let zero = || Piece {
        head: Head::Circle { filled: false },
        back: 1.5,
        scale: 0.8,
    };
    let one = |back| piece(Head::One, back);
    let many = || piece(Head::Many, 0.);
    let head = match name {
        "bar" => Head::Bar,
        "dot" | "circle" => Head::Circle { filled: true },
        "circle_outline" => Head::Circle { filled: false },
        "triangle" => Head::Triangle { filled: true },
        "triangle_outline" => Head::Triangle { filled: false },
        "diamond" => Head::Diamond { filled: true },
        "diamond_outline" => Head::Diamond { filled: false },
        // Os nomes `crowfoot_*` são os antigos.
        "cardinality_one" | "crowfoot_one" => return vec![one(0.)],
        "cardinality_many" | "crowfoot_many" => return vec![many()],
        "cardinality_one_or_many" | "crowfoot_one_or_many" => return vec![many(), one(-0.25)],
        "cardinality_exactly_one" => return vec![one(-0.5), one(0.)],
        "cardinality_zero_or_one" => return vec![zero(), one(-0.5)],
        "cardinality_zero_or_many" => return vec![many(), zero()],
        _ => Head::Arrow,
    };
    vec![piece(head, 0.)]
}

impl Head {
    fn size(self) -> f64 {
        match self {
            Head::Arrow => 25.,
            Head::Diamond { .. } => 12.,
            Head::One => 20.,
            _ => 15.,
        }
    }

    /// A abertura em graus, com a ponta do tamanho `drawn`.
    fn angle(self, drawn: f64) -> f64 {
        match self {
            Head::Bar => 90.,
            // A seta pequena abre um pouco mais, para não virar um risco.
            Head::Arrow => 20. + 10. * ((25. - drawn) / 15.).clamp(0., 1.),
            _ => 25.,
        }
    }
}

/// A ponta e o ponto do risco um pouco antes dela, que dá a direção.
fn end_of(shaft: &[Op], start: bool) -> Option<(Point, Point)> {
    let index = if start {
        1
    } else {
        shaft.len().checked_sub(1)?
    };
    let &Op::Curve([a, b, c, d, e, f]) = shaft.get(index)? else {
        return None;
    };
    let p0 = match *shaft.get(index.checked_sub(1)?)? {
        Op::Move(point) | Op::Line(point) => point,
        Op::Curve([.., x, y]) => [x, y],
    };
    let (p1, p2, p3) = ([a, b], [c, d], [e, f]);
    let t: f64 = 0.3;
    let at = |i: usize| {
        let pick = |point: Point| point.get(i).copied().unwrap_or_default();
        (1. - t).powi(3) * pick(p3)
            + 3. * t * (1. - t).powi(2) * pick(p2)
            + 3. * t * t * (1. - t) * pick(p1)
            + pick(p0) * t.powi(3)
    };
    Some((if start { p0 } else { p3 }, [at(0), at(1)]))
}

/// O trecho da ponta e o vizinho dele, nos pontos do elemento.
fn last_segment(points: &[Point], start: bool) -> (Point, Point) {
    let mut ordered = points.iter().copied();
    let (end, near) = if start {
        (ordered.next(), ordered.next())
    } else {
        let mut reversed = ordered.rev();
        (reversed.next(), reversed.next())
    };
    (end.unwrap_or_default(), near.unwrap_or_default())
}

/// Os vértices da parte: a ponta primeiro (menos no pé de galinha, em que ela é
/// o vértice de trás).
fn vertices(
    element: &Element,
    points: &[Point],
    shaft: &[Op],
    start: bool,
    part: &Piece,
) -> Option<Vec<Point>> {
    let (tip, before) = end_of(shaft, start)?;
    let (dx, dy) = (tip[0] - before[0], tip[1] - before[1]);
    let distance = dx.hypot(dy);
    if distance == 0. {
        return None;
    }
    let (nx, ny) = (dx / distance, dy / distance);
    let (end, near) = last_segment(points, start);
    let length = (end[0] - near[0]).hypot(end[1] - near[1]);
    let limit = match part.head {
        Head::Diamond { .. } => 0.25,
        _ => 0.5,
    };
    let size = part.head.size().min(length * limit);
    let tip = [
        tip[0] - nx * size * part.back,
        tip[1] - ny * size * part.back,
    ];
    let back = [tip[0] - nx * size, tip[1] - ny * size];
    if let Head::Circle { .. } = part.head {
        let diameter = size + shapes::stroke_width(element) - 2.;
        return Some(vec![tip, [diameter * part.scale, 0.]]);
    }
    let angle = part.head.angle(size).to_radians();
    if part.head == Head::Many {
        let left = rotate(tip, back, -angle);
        return Some(vec![back, left, rotate(tip, back, angle)]);
    }
    let left = rotate(back, tip, -angle);
    let right = rotate(back, tip, angle);
    if let Head::Diamond { .. } = part.head {
        let (dx, dy) = if start {
            (near[0] - tip[0], near[1] - tip[1])
        } else {
            (tip[0] - near[0], tip[1] - near[1])
        };
        let away = if start { size * 2. } else { -size * 2. };
        let opposite = rotate([tip[0] + away, tip[1]], tip, dy.atan2(dx));
        return Some(vec![tip, left, opposite, right]);
    }
    Some(vec![tip, left, right])
}

/// Preenche pelo próprio risco: o fundo do rough treme à parte e, numa forma
/// deste tamanho, aparece fora do contorno.
fn filled(outline: Vec<Path>) -> Vec<Path> {
    let ops = outline.iter().flat_map(|path| &path.ops).enumerate();
    let ops = ops.map(|(ix, op)| match *op {
        Op::Move(to) if ix > 0 => Op::Line(to),
        op => op,
    });
    let fill = Path {
        part: Part::Solid,
        ops: ops.collect(),
    };
    [fill].into_iter().chain(outline).collect()
}

struct Arrow<'a> {
    element: &'a Element,
    style: Style,
    ink: Ink,
    /// O fundo do quadro, que enche as pontas vazadas.
    canvas: String,
}

impl Arrow<'_> {
    /// As linhas das pontas são cheias, mesmo numa seta tracejada.
    fn lines(&self, segments: &[[Point; 2]], out: &mut String) {
        let mut style = self.style.clone();
        style.roughness = style.roughness.min(1.);
        let ink = Ink {
            stroke: self.ink.stroke.clone(),
            background: "none".into(),
            width: self.ink.width,
            dash: (self.element.stroke_style == "dotted")
                .then(|| [1.5, 4. + shapes::stroke_width(self.element)]),
            rule: "nonzero",
        };
        for [from, to] in segments {
            shapes::write_paths(&rough::line(*from, *to, &style), &ink, out);
        }
    }

    /// Uma ponta fechada, com o fundo na cor do traço ou na do quadro.
    fn closed(&self, outline: Vec<Path>, solid: bool, out: &mut String) {
        let background = if solid {
            self.ink.stroke.clone()
        } else {
            self.canvas.clone()
        };
        let ink = Ink {
            stroke: self.ink.stroke.clone(),
            background,
            width: self.ink.width,
            dash: None,
            rule: "nonzero",
        };
        shapes::write_paths(&filled(outline), &ink, out);
    }

    fn draw(&self, head: Head, vertices: &[Point], out: &mut String) {
        let mut style = self.style.clone();
        style.single = true;
        match (head, vertices) {
            (Head::Circle { filled }, &[center, [diameter, _]]) => {
                style.roughness = style.roughness.min(0.5);
                let circle = rough::ellipse(center, diameter, diameter, &style);
                self.closed(circle, filled, out);
            }
            (Head::Triangle { filled } | Head::Diamond { filled }, corners) => {
                style.roughness = style.roughness.min(1.);
                style.keep_corners = true;
                self.closed(rough::polygon(corners, &style), filled, out);
            }
            (Head::One, &[_, left, right]) => self.lines(&[[left, right]], out),
            (_, &[point, left, right]) => self.lines(&[[left, point], [right, point]], out),
            _ => {}
        }
    }
}

pub(super) fn draw(
    context: &Context,
    element: &Element,
    points: &[Point],
    shaft: &[Op],
    out: &mut String,
) {
    let background = context.scene.app_state.get("viewBackgroundColor");
    let background = background.and_then(Value::as_str).unwrap_or("#ffffff");
    let arrow = Arrow {
        element,
        style: shapes::style(element, false),
        ink: shapes::ink(context, element),
        canvas: color(background, context.theme)
            .or_else(|| color("#ffffff", context.theme))
            .unwrap_or_default(),
    };
    // Sem o campo, a seta tem ponta no fim; `null` tira a ponta.
    for (key, start, absent) in [
        ("startArrowhead", true, None),
        ("endArrowhead", false, Some("arrow")),
    ] {
        let name = match element.raw.get(key) {
            None => absent,
            Some(value) => value.as_str(),
        };
        for part in name.map(pieces).unwrap_or_default() {
            if let Some(vertices) = vertices(element, points, shaft, start, &part) {
                arrow.draw(part.head, &vertices, out);
            }
        }
    }
}
