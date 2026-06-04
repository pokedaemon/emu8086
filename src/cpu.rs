use std::{io::{self, Read, Stdout, Write}};

const ZF: u16 = 1 << 6;
const SF: u16 = 1 << 7;

fn split_u16(value: u16) -> (u8, u8) {
    ((value & 0x00FF) as u8, (value >> 8) as u8)
}

fn collect_u16(bytes: (u8, u8)) -> u16 {
    (bytes.1 as u16) << 8 | (bytes.0 as u16)
}

pub struct CPU<T> {
    // common
    ax: u16,
    bx: u16,
    cx: u16,
    dx: u16,
    
    // pointers
    sp: u16,
    bp: u16,
    si: u16,
    di: u16,
    
    // special
    ip: u16,
    flags: u16,

    memory: Vec<u8>,

    halted: bool,

    stream: T,
}

impl CPU<Stdout> {
    pub fn new() -> Self {
        CPU {
            ax: 0,
            bx: 0,
            cx: 0,
            dx: 0,
            sp: 0x7FFE,
            bp: 0,
            si: 0,
            di: 0,
            ip: 0,
            flags: 0,
            memory: vec![0u8; 1024 * 1024], // 1MB of memory
            halted: false,

            stream: io::stdout(),
        }
    }
}

impl<W> CPU<W>
where 
    W: Write
{
    pub fn with_stream(stream: W) -> Self {
        CPU {
            ax: 0,
            bx: 0,
            cx: 0,
            dx: 0,
            sp: 0x7FFE,
            bp: 0,
            si: 0,
            di: 0,
            ip: 0,
            flags: 0,
            memory: vec![0u8; 1024 * 1024], // 1MB of memory
            halted: false,

            stream: stream,
        }
    }

    fn mem_read(&self, addr: u32) -> u8 {
        if let Some(value) = self.memory.get(addr as usize) { 
            *value 
        } else { 
            panic!("Read out of bounds") 
        }
    }

    fn mem_read_u16(&self, addr: u32) -> u16 {
        collect_u16((self.mem_read(addr), self.mem_read(addr + 1)))
    }

    fn mem_write(&mut self, addr: u32, value: u8) {
        if let Some(mem_byte) = self.memory.get_mut(addr as usize) {
            *mem_byte = value
        } else {
            panic!("Write out of bounds")
        }
    }

    fn mem_write_u16(&mut self, addr: u32, value: u16) {
        let (lo, hi) = split_u16(value);
        
        self.mem_write(addr, lo);
        self.mem_write(addr + 1, hi);
    }

    fn fetch(&mut self) -> u8 {
        let ip = self.ip as u32;
        let byte = self.mem_read(ip);

        self.ip += 1;

        byte
    }

    fn fetch_u16(&mut self) -> u16 {
        let lo = self.fetch();
        let hi = self.fetch();

        (hi as u16) << 8 | (lo as u16)
    }

    fn execute(&mut self) {
        match self.fetch() {
            // mov
            op @ 0xB8..=0xBF => {                       
                let value = self.fetch_u16();
                match op {
                    0xB8 => self.ax = value,
                    0xB9 => self.cx = value,
                    0xBA => self.dx = value,
                    0xBB => self.bx = value,
                    0xBC => self.sp = value,
                    0xBD => self.bp = value,
                    0xBE => self.si = value,
                    0xBF => self.di = value,
                    _ => unreachable!()
                }
            },                                   
            // add
            0x03 => {
                if let 0xC3 = self.fetch() {
                    let value = self.ax.wrapping_add(self.bx);
                    self.ax = value;

                    self.update_flags_u16(value);
                }
            },
            // add ax, imm16
            0x05 => {
                let fetched = self.fetch_u16();
                let value = self.ax.wrapping_add(fetched);

                self.ax = value;
                self.update_flags_u16(value);
            },                                     
            // sub
            0x2B => {
                if let 0xC3 = self.fetch() {
                    let value = self.ax.wrapping_sub(self.bx);
                    self.ax = value;

                    self.update_flags_u16(value);
                }
            },
            // jmp jz jnz                                 
            // better take jz and jnz in another arm
            // but is worked and is fine
            op @ (0xEB | 0xE9 | 0x74 | 0x75) => {
                let offset: i16 = match op {
                    0xEB | 0x74 | 0x75 => {
                        self.fetch() as i8 as i16
                    },                                    
                    0xE9 => {
                        self.fetch_u16() as i16
                    },
                    _ => {
                        unreachable!()
                    }                            
                };
                
                let mut res_zf = self.check_flag(ZF);
                if op == 0x75 { res_zf = !res_zf }

                // if op is jz or jnz and flag is true or op is just jmp
                if ((op == 0x74 || op == 0x75) && res_zf) || (op == 0xE9 || op == 0xEB) {
                    self.ip = self.ip.wrapping_add_signed(offset);
                }
            },  
            // push
            op @ 0x50..=0x57 => {
                match op {
                    0x50 => {
                        self.stack_push(self.ax);
                    },
                    0x53 => {
                        self.stack_push(self.bx);
                    },
                    _ => {
                        unimplemented!("PUSH only 0x50(AX)/0x53(BX) opcodes implemented!")
                    }
                }
            },   
            // pop
            op @ 0x58..=0x5B => {
                match op {
                    0x58 => {
                        self.ax = self.stack_pop();
                    },
                    0x5B => {
                        self.bx = self.stack_pop();
                    },
                    _ => {
                        unimplemented!("POP only 0x58(AX)/0x5B(BX) opcodes implemented!")
                    }
                }
            },
            // ret
            0xC3 => {
                self.ip = self.stack_pop();
            },
            // call rel16
            0xE8 => {
                let offset = self.fetch_u16() as i16;
                self.stack_push(self.ip);
                self.ip = self.ip.wrapping_add_signed(offset);
            },
            // int
            0xCD => {
                let code = self.fetch();
                if code == 0x21 {
                    let ah = (self.ax >> 8) as u8;

                    match ah {
                        // print in stream
                        0x09 => {
                            let mut addr = self.dx;
                            while let symbol = self.mem_read(addr as u32) && symbol != b'$' {
                                if let Err(e ) = self.stream.write_all(&[symbol]) {
                                    panic!("Write error! {e}")
                                }
                                addr += 1;
                            }
                        },
                        // halt
                        0x4C => {
                            self.halted = true;
                            self.ip = 0x00;
                        },
                        _ => unimplemented!("Only syscall 0x09 and 0x4c implemented!")
                    }
                }
            },
            // mov ax, [imm16]
            0xA1 => {
                let address = self.fetch_u16();
                self.ax = self.mem_read_u16(address as u32);
            },
            // mov [imm16], ax
            0xA3 => {
                let address = self.fetch_u16();
                self.mem_write_u16(address as u32, self.ax);
            },
            op @ _ => {
                println!("Unknown opcode: 0x{:02X} at IP: 0x{:04X}", op, self.ip - 1);
                unreachable!()
            }
        }
    }

    pub fn load_program(&mut self, program: &[u8]) {
        program
            .iter()
            .enumerate()
            .for_each(|(idx, &value)| self.mem_write(idx as u32, value));
    }

    fn update_flags_u16(&mut self, result: u16) {
        self.flags &= !(ZF | SF);
        
        if result == 0 {
            self.flags |= ZF;
        }

        if result & 0x8000 != 0 {
            self.flags |= SF;
        }
    }

    fn check_flag(&self, flag: u16) -> bool {
        if self.flags & flag == 0 {
            false
        } else {
            true
        }
    }

    fn stack_push(&mut self, value: u16) {
        self.sp -= 2;
        self.mem_write_u16(self.sp as u32, value);
    }

    fn stack_pop(&mut self) -> u16 {
        let value = self.mem_read_u16(self.sp as u32);
        self.sp += 2;
        value
    }

    pub fn run(&mut self) {
        while !self.halted {
            self.execute();
        }
    }
}

impl<R> CPU<R>
where
    R: Read + Write 
{
    pub fn into_stream(self) -> R {
        self.stream
    }
}

#[cfg(test)]
mod tests {
    use std::{io::{BufWriter, Cursor, Read}, sync::mpsc, thread, time::Duration};
    use crate::{cpu::CPU, cpu::collect_u16, cpu::split_u16};

    #[test]
    pub fn test_split_u16() {
        assert_eq!(split_u16(0x1234), (0x34, 0x12));
        assert_eq!(split_u16(0x5678), (0x78, 0x56));
    }

    #[test]
    pub fn test_collect_u16() {
        assert_eq!(collect_u16((0x34, 0x12)), 0x1234);
        assert_eq!(collect_u16((0x78, 0x56)), 0x5678);
    }

    #[test]
    pub fn test_stack() {
        // this test should swap ax and bx using stack
        let mut cpu = CPU::new();
        cpu.sp = 0xFFFE;
        
        cpu.load_program(&[
            0xB8, 0x34, 0x12,  // MOV AX, 0x1234
            0xBB, 0x78, 0x56,  // MOV BX, 0x5678
            0x50,              // PUSH AX
            0x53,              // PUSH BX
            0x58,              // POP AX  
            0x5B,              // POP BX   
        ]);

        for _ in 0..6 {
            cpu.execute();
        }

        assert_eq!(cpu.ax, 0x5678);
        assert_eq!(cpu.bx, 0x1234);
    }

    #[test]
    pub fn test_call_ret() {
        let (tx, rx) = mpsc::channel();

        thread::spawn(move || {
            let mut cpu = CPU::new();
            cpu.sp = 0x7FFE;
            cpu.load_program(&[
                0xB8, 0x00, 0x00,  // MOV AX, 0
                0xE8, 0x02, 0x00,  // CALL → 0x08
                0xEB, 0xFE,        // JMP -2 (trap)
                0x05, 0x05, 0x00,  // ADD AX, 5
                0xC3,              // RET
            ]);

            for _ in 0..4 {
                cpu.execute();
            }

            assert_eq!(cpu.ax, 5);
            tx.send(()).ok();
        });

        if rx.recv_timeout(Duration::from_secs(1)).is_err() {
            panic!("Timeout. Probably endless loop");
        }
    }

    #[test]
    pub fn test_interrupt_on_exit_and_print() {
        let buffer = Cursor::new(Vec::new());
        let mut cpu = CPU::with_stream(buffer);
        
        cpu.sp = 0x7FFE;
        cpu.load_program(&[
            0xB8, 0x00, 0x09,  // 0x00: MOV AX, 0x0009  (AH=0x09)
            0xBA, 0x0D, 0x00,  // 0x03: MOV DX, 0x0007  (addr of string)
            0xCD, 0x21,        // 0x06: INT 21h
            0xB8, 0x00, 0x4C,
            0xCD, 0x21,
            b'H', b'i', b'!', b'\r', b'\n', b'$',  // 0x08
        ]);

        cpu.run();

        let buffer = cpu.into_stream();
        let res = buffer.into_inner();

        assert_eq!(res, b"Hi!\r\n");
    }
}
