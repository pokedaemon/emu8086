mod cpu;

use std::io::{self, Cursor};

use cpu::CPU;

fn main() {
    let mut cpu = CPU::new();
    cpu.load_program(&[
        0xB8, 0x00, 0x09,  // 0x00: MOV AX, 0x0009  (AH=0x09)
        0xBA, 0x0D, 0x00,  // 0x03: MOV DX, 0x0007  (addr of string)
        0xCD, 0x21,        // 0x06: INT 21h
        0xB8, 0x00, 0x4C,
        0xCD, 0x21,
        b'H', b'i', b'!', b'\r', b'\n', b'$',  // 0x08
    ]);

    cpu.run();
}
