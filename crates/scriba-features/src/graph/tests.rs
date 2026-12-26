use super::*;

fn ring(n: usize) -> Vec<(usize, usize)> {
    (0..n).map(|i| (i, (i + 1) % n)).collect()
}

fn layout(count: usize, edges: &[(usize, usize)], params: Params) -> Layout {
    Layout::new(count, edges, &[], &[], params)
}

fn distance(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn finite(layout: &Layout) -> bool {
    layout
        .positions()
        .iter()
        .all(|p| p[0].is_finite() && p[1].is_finite())
}

#[test]
fn same_seed_same_result_other_seed_differs() {
    let run = |seed| {
        let mut layout = layout(
            200,
            &ring(200),
            Params {
                seed,
                ..Params::default()
            },
        );
        layout.run(1000);
        layout.positions().to_vec()
    };
    assert_eq!(run(7), run(7));
    assert_ne!(run(7), run(8));
}

#[test]
fn converges_and_stops_moving() {
    let mut layout = layout(300, &ring(300), Params::default());
    let mut steps = 0;
    while layout.step() {
        steps += 1;
        assert!(steps < 1000, "não assentou");
    }
    assert!(layout.settled());
    let before = layout.positions().to_vec();
    assert!(!layout.step());
    assert_eq!(before, layout.positions());
    assert!(finite(&layout));
}

#[test]
fn the_last_steps_barely_move() {
    let mut layout = layout(120, &ring(120), Params::default());
    layout.run(280);
    let before = layout.positions().to_vec();
    layout.run(10);
    let worst = before
        .iter()
        .zip(layout.positions())
        .map(|(&a, &b)| distance(a, b))
        .fold(0.0f32, f32::max);
    assert!(worst < 10., "ainda andando {worst}");
}

#[test]
fn zero_and_one_node() {
    for count in [0, 1] {
        let mut layout = layout(count, &[(0, 0), (0, 5)], Params::default());
        assert_eq!(layout.len(), count);
        assert!(layout.settled());
        assert!(!layout.step());
        layout.reheat(1.);
        assert!(!layout.step());
        assert!(finite(&layout));
    }
}

#[test]
fn coincident_points_separate_without_nan() {
    let initial = vec![Some([3.0, 3.0]); 50];
    let mut layout = Layout::new(50, &ring(50), &[], &initial, Params::default());
    // Tudo guardado: parado até ser aquecido.
    assert!(layout.settled());
    layout.reheat(1.);
    layout.run(1000);
    assert!(finite(&layout));
    for i in 0..50 {
        for j in i + 1..50 {
            assert!(
                distance(layout.positions()[i], layout.positions()[j]) > 1.,
                "{i} e {j} juntos"
            );
        }
    }
}

#[test]
fn disconnected_components_stay_near_each_other() {
    // Três anéis e vinte pontos soltos.
    let mut edges = Vec::new();
    for component in 0..3 {
        edges.extend((0..20).map(|i| (component * 20 + i, component * 20 + (i + 1) % 20)));
    }
    let mut layout = layout(80, &edges, Params::default());
    layout.run(1000);
    assert!(finite(&layout));
    let farthest = layout
        .positions()
        .iter()
        .map(|&p| distance(p, [0., 0.]))
        .fold(0.0f32, f32::max);
    assert!(farthest < 1000., "{farthest}");
}

#[test]
fn loose_points_settle_beside_the_linked_ones() {
    // Um anel de dez e vinte pontos soltos, com as forças do grafo de notas.
    let params = Params {
        repulsion: 400.,
        link_distance: 110.,
        ..Params::default()
    };
    let mut layout = layout(30, &ring(10), params);
    layout.run(1000);
    let reach = |range: std::ops::Range<usize>| {
        layout.positions()[range]
            .iter()
            .map(|&p| distance(p, [0., 0.]))
            .fold(0.0f32, f32::max)
    };
    let (ring, loose) = (reach(0..10), reach(10..30));
    // Do lado de fora do anel, mas perto dele.
    assert!(loose > ring && loose < ring * 1.5, "{ring} {loose}");
}

#[test]
fn linked_points_end_closer_than_the_average_pair() {
    let edges = ring(100);
    let mut layout = layout(100, &edges, Params::default());
    layout.run(1000);
    let p = layout.positions();
    let linked: f32 = edges
        .iter()
        .map(|&(a, b)| distance(p[a], p[b]))
        .sum::<f32>()
        / 100.;
    let mut all = 0.;
    for i in 0..100 {
        for j in i + 1..100 {
            all += distance(p[i], p[j]);
        }
    }
    let average = all / 4950.;
    assert!(linked * 2. < average, "{linked} {average}");
}

#[test]
fn groups_pull_their_members_together() {
    let groups: Vec<u32> = (0..60).map(|i| i % 3).collect();
    let spread = |params: Params| {
        let mut layout = Layout::new(60, &[], &groups, &[], params);
        layout.run(1000);
        let p = layout.positions();
        let (mut same, mut other) = ((0., 0), (0., 0));
        for i in 0..60 {
            for j in i + 1..60 {
                let entry = if groups[i] == groups[j] {
                    &mut same
                } else {
                    &mut other
                };
                entry.0 += distance(p[i], p[j]);
                entry.1 += 1;
            }
        }
        (same.0 / same.1 as f32) / (other.0 / other.1 as f32)
    };
    assert!(spread(Params::default()) < 0.8);
}

#[test]
fn pinned_point_stays_where_it_was_put() {
    let mut layout = layout(30, &ring(30), Params::default());
    layout.pin(4, [500., -200.]);
    layout.run(1000);
    assert_eq!(layout.positions()[4], [500., -200.]);
    assert!(layout.is_pinned(4));
    // Os vizinhos vêm atrás dele.
    assert!(distance(layout.positions()[3], [500., -200.]) < 300.);
    layout.pin(4, [f32::NAN, 0.]);
    assert_eq!(layout.positions()[4], [500., -200.]);
    layout.unpin(4);
    layout.reheat(1.);
    layout.run(1000);
    assert_ne!(layout.positions()[4], [500., -200.]);
}

#[test]
fn saved_positions_are_kept_and_new_points_appear_near_neighbours() {
    let mut first = layout(40, &ring(40), Params::default());
    first.run(1000);
    let saved: Vec<Option<Point>> = first.positions().iter().map(|&p| Some(p)).collect();
    let again = Layout::new(40, &ring(40), &[], &saved, Params::default());
    assert!(again.settled());
    assert_eq!(again.positions(), first.positions());

    let mut edges = ring(40);
    edges.push((40, 7));
    let grown = Layout::new(41, &edges, &[], &saved, Params::default());
    assert!(!grown.settled());
    assert_eq!(&grown.positions()[..40], first.positions());
    assert!(distance(grown.positions()[40], first.positions()[7]) <= 50.);

    let broken = vec![Some([f32::INFINITY, 0.]); 40];
    let fresh = Layout::new(40, &ring(40), &[], &broken, Params::default());
    assert!(finite(&fresh));
}
