use serde_json::Value;

use super::*;

/// `tests/files/rough.json`: uma amostra de cada forma, tirada do rough.js 4.6.4.
#[test]
fn the_hand_drawn_lines_are_those_of_rough_js() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../tests/files/rough.json")).unwrap();
    let number = |value: &Value| value.as_f64().unwrap_or_default();
    for case in &cases {
        let options = &case["o"];
        let mut style = Style::new(options["seed"].as_i64().unwrap() as i32);
        style.roughness = number(&options["roughness"]);
        style.single = options["disableMultiStroke"] == true;
        style.keep_corners = options["preserveVertices"] == true;
        style.gap = number(&options["hachureGap"]);
        style.curve_fitting = options["curveFitting"].as_f64().unwrap_or(0.95);
        style.fill = match options["fillStyle"].as_str() {
            Some("hachure") => Some(Fill::Hachure),
            Some("cross-hatch") => Some(Fill::CrossHatch),
            Some("solid") => Some(Fill::Solid),
            _ => None,
        };
        let args = case["args"].as_array().unwrap();
        let points = || {
            let points = args
                .iter()
                .map(|point| [number(&point[0]), number(&point[1])]);
            points.collect::<Vec<_>>()
        };
        let arg = |ix: usize| number(&args[ix]);
        let ours = match case["shape"].as_str().unwrap() {
            "rectangle" => rectangle(arg(0), arg(1), &style),
            "ellipse" => ellipse([arg(0) / 2., arg(1) / 2.], arg(0), arg(1), &style),
            "arc" => arc([60., 40.], arg(0), arg(1), arg(2), arg(3), &style),
            "polygon" => polygon(&points(), &style),
            "curve" => curve(&points(), &style),
            "polyline" => polyline(&points(), &style),
            _ => {
                let (w, h, r) = (arg(0), arg(1), arg(2));
                let q = quadratic;
                let segments = [
                    Op::Move([r, 0.]),
                    Op::Line([w - r, 0.]),
                    q([w - r, 0.], [w, 0.], [w, r]),
                    Op::Line([w, h - r]),
                    q([w, h - r], [w, h], [w - r, h]),
                    Op::Line([r, h]),
                    q([r, h], [0., h], [0., h - r]),
                    Op::Line([0., r]),
                    q([0., r], [0., 0.], [r, 0.]),
                ];
                path(&segments, &style)
            }
        };
        assert_same_lines(case, &ours);
    }
}

fn assert_same_lines(case: &Value, ours: &[Path]) {
    let theirs = case["sets"].as_array().unwrap();
    let name = format!("{} {}", case["name"], case["o"]);
    assert_eq!(ours.len(), theirs.len(), "{name}");
    for (ours, theirs) in ours.iter().zip(theirs) {
        let part = match theirs["type"].as_str() {
            Some("path") => Part::Outline,
            Some("fillPath") => Part::Solid,
            _ => Part::Sketch,
        };
        let ops = theirs["ops"].as_array().unwrap();
        assert_eq!((ours.part, ours.ops.len()), (part, ops.len()), "{name}");
        for (op, expected) in ours.ops.iter().zip(ops) {
            let (command, data): (&str, &[f64]) = match op {
                Op::Move(to) => ("move", to),
                Op::Line(to) => ("lineTo", to),
                Op::Curve(curve) => ("bcurveTo", curve),
            };
            assert_eq!(expected["op"], command, "{name}");
            for (value, expected) in data.iter().zip(expected["data"].as_array().unwrap()) {
                let difference = (value - expected.as_f64().unwrap()).abs();
                assert!(difference < 1e-6, "{name}: {difference}");
            }
        }
    }
}
