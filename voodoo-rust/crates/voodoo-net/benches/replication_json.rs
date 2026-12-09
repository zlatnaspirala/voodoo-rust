use std::{hint::black_box, time::Instant};
use voodoo_net::ReplicationPacket;

fn main() {
    let packet = ReplicationPacket::TransformSnapshot {
        entity_slot: 42,
        pos: [12.5, -3.25, 101.0],
        rot: [0.0, 0.707, 0.0, 0.707],
    };
    let encoded = serde_json::to_vec(&packet).unwrap();
    let iterations = 1_000_000usize;
    let start = Instant::now();
    for _ in 0..iterations { black_box(serde_json::to_vec(black_box(&packet)).unwrap()); }
    let encode = start.elapsed();
    let start = Instant::now();
    for _ in 0..iterations { black_box(serde_json::from_slice::<ReplicationPacket>(black_box(&encoded)).unwrap()); }
    let decode = start.elapsed();
    println!("JSON TransformSnapshot: {} bytes; {} encodes {:?}; {} decodes {:?}", encoded.len(), iterations, encode, iterations, decode);
}
