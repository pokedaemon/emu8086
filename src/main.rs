mod cpu;

use std::env::{args};

use cpu::CPU;

fn main() {
    let args: Vec<String> = args().collect();
    let path = &args[1];

    let program = std::fs::read(path).unwrap();

    let mut cpu = CPU::new();
    cpu.load_program(&program);

    cpu.run();
}
