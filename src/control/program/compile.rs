//! A small line grammar and precedence parser. All jumps except a bounded
//! sum move forward. Every expression leaves one value. Every statement
//! consumes its result before the next statement or a branch target.
use super::*;

pub(super) fn compile(source: &str) -> Result<Program, Error> {
    if source.len() > SOURCE_LIMIT {
        return Err(Error {
            line: 0,
            fault: Fault::Source,
        });
    }
    let mut p = Compiler::default();
    for (i, line) in source.lines().enumerate() {
        p.rest = line.split('#').next().unwrap().trim();
        if p.rest.is_empty() {
            continue;
        }
        p.line = (i + 1) as u16;
        p.statement().map_err(|fault| Error {
            line: p.line,
            fault,
        })?;
        if !p.rest.is_empty() {
            return Err(Error {
                line: p.line,
                fault: Fault::Syntax,
            });
        }
        debug_assert_eq!(p.height, 0);
    }
    if let Some(&pc) = p.blocks.last() {
        return Err(Error {
            line: p.code[pc].line,
            fault: Fault::Block,
        });
    }
    if p.code.is_empty() {
        return Err(Error {
            line: 0,
            fault: Fault::Statement,
        });
    }
    Ok(Program {
        source: source.into(),
        code: p.code.into_boxed_slice(),
    })
}

#[derive(Default)]
struct Compiler<'a> {
    rest: &'a str,
    line: u16,
    code: Vec<Instruction>,
    blocks: Vec<usize>,
    locals: Vec<&'a str>,
    height: usize,
    sums: usize,
}

fn register(name: &str) -> Option<u8> {
    match name.as_bytes() {
        [b'm', n @ b'0'..=b'7'] => Some(n - b'0'),
        _ => None,
    }
}

impl<'a> Compiler<'a> {
    fn push(&mut self, op: Op) -> Result<(), Fault> {
        if self.code.len() >= CODE {
            return Err(Fault::Size);
        }
        match op {
            Op::Read(_) | Op::Const(_) | Op::Local(_) | Op::Recall(_) | Op::Sum(_) => {
                self.height += 1
            }
            Op::Set(_) | Op::Bind(_) | Op::Unless(_) | Op::Binary(_) | Op::Next(_) | Op::Wait => {
                self.height -= 1
            }
            Op::Clamp => self.height -= 2,
            _ => {}
        }
        if self.height > DEPTH {
            return Err(Fault::Nesting);
        }
        self.code.push(Instruction {
            op,
            line: self.line,
        });
        Ok(())
    }

    fn eat(&mut self, prefix: &str) -> bool {
        if let Some(tail) = self.rest.strip_prefix(prefix) {
            self.rest = tail.trim_start();
            return true;
        }
        false
    }
    fn need(&mut self, prefix: &str) -> Result<(), Fault> {
        if self.eat(prefix) {
            Ok(())
        } else {
            Err(Fault::Syntax)
        }
    }
    fn name(&mut self) -> Result<&'a str, Fault> {
        if !self.rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Err(Fault::Name);
        }
        let n = self
            .rest
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        let (name, tail) = self.rest.split_at(n);
        self.rest = tail.trim_start();
        Ok(name)
    }
    fn literal(&mut self) -> Result<(), Fault> {
        let start = self.rest;
        let digits = |c: char| c.is_ascii_digit();
        let tail = start.trim_start_matches(digits);
        let tail = tail
            .strip_prefix('.')
            .map_or(tail, |t| t.trim_start_matches(digits));
        let tail = if let Some(exp) = tail.strip_prefix(['e', 'E']) {
            exp.strip_prefix(['-', '+'])
                .unwrap_or(exp)
                .trim_start_matches(digits)
        } else {
            tail
        };
        let v = start[..start.len() - tail.len()]
            .parse::<f64>()
            .map_err(|_| Fault::Number)?;
        if !v.is_finite() {
            return Err(Fault::Number);
        }
        self.rest = tail.trim_start();
        self.push(Op::Const(v))
    }

    fn statement(&mut self) -> Result<(), Fault> {
        let name = self.name()?;
        match name {
            "if" => {
                if self.blocks.len() == DEPTH {
                    return Err(Fault::Nesting);
                }
                self.expr(0, 0)?;
                self.blocks.push(self.code.len());
                self.push(Op::Unless(0))
            }
            "else" => {
                let start = self.blocks.last_mut().ok_or(Fault::Block)?;
                let Op::Unless(_) = self.code[*start].op else {
                    return Err(Fault::Block);
                };
                self.code[*start].op = Op::Unless(self.code.len() as u16 + 1);
                *start = self.code.len();
                self.push(Op::Jump(0))
            }
            "end" => {
                let i = self.blocks.pop().ok_or(Fault::Block)?;
                let end = self.code.len() as u16;
                self.code[i].op = match self.code[i].op {
                    Op::Unless(_) => Op::Unless(end),
                    Op::Jump(_) => Op::Jump(end),
                    _ => unreachable!(),
                };
                Ok(())
            }
            "wait" => {
                if self.name()? != "until" {
                    return Err(Fault::Statement);
                }
                self.expr(0, 0)?;
                self.push(Op::Wait)
            }
            "stop" => self.push(Op::Stop),
            "sas" => {
                let hold = match self.name()? {
                    "off" => None,
                    "damp" => Some(Hold::Inertial),
                    "prograde" => Some(Hold::Prograde),
                    "retrograde" => Some(Hold::Retrograde),
                    "upright" => Some(Hold::Upright),
                    _ => return Err(Fault::Statement),
                };
                self.push(Op::Sas(hold))
            }
            "assist" => self.push(Op::Assist),
            "priority" => {
                let priority = match self.name()? {
                    "turn" => Priority::Attitude,
                    "move" => Priority::Translation,
                    _ => return Err(Fault::Statement),
                };
                self.push(Op::Priority(priority))
            }
            "let" => {
                if self.locals.len() == LOCALS {
                    return Err(Fault::Size);
                }
                let name = self.name()?;
                if !self.blocks.is_empty()
                    || register(name).is_some()
                    || Sensor::named(name).is_some()
                    || self.locals.contains(&name)
                    || name == "pi"
                {
                    return Err(Fault::Name);
                }
                self.need("=")?;
                self.expr(0, 0)?;
                self.push(Op::Bind(self.locals.len() as u8))?;
                self.locals.push(name);
                Ok(())
            }
            _ => {
                let target = match name {
                    "throttle" => Target::Throttle,
                    "pitch" => Target::Pitch,
                    "yaw" => Target::Yaw,
                    "roll" => Target::Roll,
                    "fx" => Target::Fx,
                    "fy" => Target::Fy,
                    "fz" => Target::Fz,
                    "tx" => Target::Tx,
                    "ty" => Target::Ty,
                    "tz" => Target::Tz,
                    _ => Target::Memory(register(name).ok_or(Fault::Target)?),
                };
                self.need("=")?;
                self.expr(0, 0)?;
                self.push(Op::Set(target))
            }
        }
    }
}

impl Compiler<'_> {
    fn expr(&mut self, min: u8, level: usize) -> Result<(), Fault> {
        if level == DEPTH {
            return Err(Fault::Nesting);
        }
        let nested = level + 1;
        if self.eat("(") {
            self.expr(0, nested)?;
            self.need(")")?;
        } else if self.eat("-") {
            self.expr(6, nested)?;
            self.push(Op::Unary(Unary::Neg))?;
        } else if self.eat("!") {
            self.expr(6, nested)?;
            self.push(Op::Unary(Unary::Not))?;
        } else if self
            .rest
            .starts_with(|c: char| c.is_ascii_digit() || c == '.')
        {
            self.literal()?;
        } else {
            let name = self.name()?;
            if self.eat("(") {
                self.function(name, nested)?;
                self.need(")")?;
            } else if let Some(s) = Sensor::named(name) {
                if s.needs_slot() && self.sums == 0 {
                    return Err(Fault::Name);
                }
                self.push(Op::Read(s))?;
            } else if let Some(i) = register(name) {
                self.push(Op::Recall(i))?;
            } else if name == "pi" {
                self.push(Op::Const(std::f64::consts::PI))?;
            } else {
                let i = self
                    .locals
                    .iter()
                    .position(|&n| n == name)
                    .ok_or(Fault::Name)?;
                self.push(Op::Local(i as u8))?;
            }
        }
        use Binary::*;
        const INFIX: [(&str, u8, Binary); 12] = [
            ("||", 1, Or),
            ("&&", 2, And),
            ("==", 3, Eq),
            ("!=", 3, Ne),
            ("<=", 3, Le),
            (">=", 3, Ge),
            ("<", 3, Lt),
            (">", 3, Gt),
            ("+", 4, Add),
            ("-", 4, Sub),
            ("*", 5, Mul),
            ("/", 5, Div),
        ];
        while let Some(&(sym, p, op)) = INFIX.iter().find(|(sym, _, _)| self.rest.starts_with(sym))
        {
            if p < min {
                break;
            }
            self.need(sym)?;
            self.expr(p + 1, nested)?;
            self.push(Op::Binary(op))?;
        }
        Ok(())
    }

    fn function(&mut self, name: &str, level: usize) -> Result<(), Fault> {
        if name == "sum" {
            if self.sums == NEST {
                return Err(Fault::Nesting);
            }
            self.sums += 1;
            let pc = self.code.len();
            self.push(Op::Sum(0))?;
            self.expr(0, level)?;
            self.push(Op::Next(pc as u16 + 1))?;
            self.code[pc].op = Op::Sum(self.code.len() as u16);
            self.sums -= 1;
            return Ok(());
        }
        self.expr(0, level)?;
        let op = match name {
            "abs" => Op::Unary(Unary::Abs),
            "sqrt" => Op::Unary(Unary::Sqrt),
            "sin" => Op::Unary(Unary::Sin),
            "cos" => Op::Unary(Unary::Cos),
            "min" | "max" | "atan2" | "clamp" => {
                self.need(",")?;
                self.expr(0, level)?;
                match name {
                    "min" => Op::Binary(Binary::Min),
                    "max" => Op::Binary(Binary::Max),
                    "atan2" => Op::Binary(Binary::Atan2),
                    _ => {
                        self.need(",")?;
                        self.expr(0, level)?;
                        Op::Clamp
                    }
                }
            }
            _ => return Err(Fault::Name),
        };
        self.push(op)
    }
}
