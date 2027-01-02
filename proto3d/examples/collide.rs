//! Reads models and tests a capsule and a ray against them, with no window:
//! `env -u DISPLAY cargo run --release -p nekomata-proto3d --example collide`.
use nekomata_proto3d::ModelData;
use std::time::Instant;

fn main() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/game/models");
    let read = |name: &str| std::fs::read(format!("{dir}/{name}.glb")).unwrap();

    let fox = ModelData::load(&read("fox")).expect("fox.glb");
    println!(
        "fox: {} triangles, {} bones, {} animations",
        fox.triangles(),
        fox.bones(),
        fox.animations()
    );
    assert!(fox.bones() > 0 && fox.animations() == 3);

    let level = ModelData::load(&read("level")).expect("level.glb");
    println!("level: {} triangles", level.triangles());

    // (0, 20) is open ground at height 0; `make_models.py` puts a wall's
    // near side at z = 24 there.
    let start = Instant::now();
    let (time, normal) = level.sweep([0.0, 5.0, 20.0], 0.3, 1.8, [0.0, -10.0, 0.0]);
    println!(
        "falling 10 from height 5: stops after {:.3}, normal {normal:?}",
        time * 10.0
    );
    assert!((time * 10.0 - 5.0).abs() < 0.01 && normal[1] > 0.99);

    let (time, normal) = level.sweep([0.0, 0.1, 20.0], 0.3, 1.8, [0.0, 0.0, 10.0]);
    println!(
        "walking 10 to the wall: stops after {:.3}, normal {normal:?}",
        time * 10.0
    );
    assert!((time * 10.0 - 3.7).abs() < 0.01 && normal[2] < -0.99);

    let (time, _) = level.sweep([0.0, 0.1, 20.0], 0.3, 1.8, [1.0, 0.0, 0.0]);
    println!("walking 1 over open ground: {time:.3} of the way");
    assert_eq!(time, 1.0);
    println!("3 sweeps against the whole level: {:?}", start.elapsed());

    let start = Instant::now();
    let hit = level.ray([0.0, 1.0, 20.0], [0.0, 0.0, 1.0]);
    println!("ray to the wall: {hit:?}, {:?}", start.elapsed());
    assert!((hit.unwrap() - 4.0).abs() < 0.01);
    assert!(level.ray([0.0, 1.0, 20.0], [0.0, 1.0, 0.0]).is_none());
    println!("ok, with no window");
}
