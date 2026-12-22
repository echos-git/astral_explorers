//! Edited pieces store a stage, pose and optional propellant settings, followed by
//! detached groups on separate lines. The base KSP3 record stores the central
//! stack followed by one space-delimited record per ring.
//! Each ring stores host index, degrees, offset (cm), copies, rail code (0 for none),
//! anchor index and side stack. A dash denotes an empty stack.
use super::*;
use std::fmt::Write;
use std::str::FromStr;

const LIMIT: &str = "Design exceeds part limit";
const INVALID: &str = "Invalid attachment record";

// Preserve the historical letters and "1" rail. Escaping other codes keeps
// the whole byte range available without colliding with record separators.
fn write_code(text: &mut String, part: Part) {
    let code = part.spec().code;
    if code.is_ascii_alphabetic() || code == b'1' {
        text.push(code as char);
    } else {
        write!(text, "~{code:02X}").unwrap();
    }
}

fn read_code(data: &mut &[u8]) -> Result<Part, &'static str> {
    let code = match *data {
        [b'~', a, b, rest @ ..] => {
            *data = rest;
            let digit = |c: u8| (c as char).to_digit(16).ok_or(INVALID);
            (digit(*a)? * 16 + digit(*b)?) as u8
        }
        [c, rest @ ..] if c.is_ascii_alphabetic() || *c == b'1' => {
            *data = rest;
            *c
        }
        _ => return Err(INVALID),
    };
    Part::from_code(code).ok_or("Unrecognized part")
}

fn write_stack(text: &mut String, stack: &[Piece]) {
    if stack.is_empty() {
        text.push('-');
    }
    for piece in stack {
        write_code(text, piece.part);
        text.push((b'a' + piece.turn) as char);
    }
}

fn read_stack(data: &str, limit: usize, rotated: bool) -> Result<Vec<Piece>, &'static str> {
    let mut stack = Vec::with_capacity(limit.min(data.len() / if rotated { 2 } else { 1 }));
    let mut bytes = data.as_bytes();
    while !bytes.is_empty() {
        if stack.len() == limit {
            return Err(LIMIT);
        }
        let part = read_code(&mut bytes)?;
        if part.rail() {
            return Err(INVALID);
        }
        let mut piece = Piece::new(part);
        if rotated {
            let (turn, rest) = bytes.split_first().ok_or("Missing part rotation")?;
            piece.turn = turn.wrapping_sub(b'a');
            if piece.turn >= 24 {
                return Err("Invalid part rotation");
            }
            bytes = rest;
        }
        stack.push(piece);
    }
    Ok(stack)
}

fn number<T: FromStr>(field: Option<&str>) -> Result<T, &'static str> {
    field.and_then(|s| s.parse().ok()).ok_or(INVALID)
}

impl Craft {
    pub const MAX_SAVE_BYTES: usize = 16384;

    pub fn encode(&self) -> String {
        let mut text = self.encode_attached();
        if !self.floating.is_empty() {
            text.push('\n');
            text.push_str(&self.encode_floating());
        }
        text
    }
    fn custom_config(&self, i: usize) -> Option<Config> {
        let config = self.config(i)?;
        (config != Config::for_part(self.part(i)?)).then_some(config)
    }

    pub(super) fn encode_attached(&self) -> String {
        let mut text = if self.stage_count != 0
            || !self.floating.is_empty()
            || (0..self.logical_len())
                .any(|i| self.pose(i) != Some(Pose::default()) || self.custom_config(i).is_some())
        {
            format!("KSP4 {} ", self.stage_count)
        } else {
            String::from("KSP3 ")
        };
        write_stack(&mut text, &self.stack);
        for r in &self.rings {
            write!(text, " {},{},{},{},", r.host, r.degrees, r.offset, r.copies).unwrap();
            if let Some(rail) = r.rail {
                write_code(&mut text, rail);
            } else {
                text.push('0');
            }
            write!(text, ",{},", r.anchor).unwrap();
            write_stack(&mut text, &r.stack);
        }
        for i in 0..self.logical_len() {
            let stage = self.action_stage(i);
            let pose = self.pose(i).unwrap();
            let config = self.custom_config(i);
            if stage.is_none() && pose == Pose::default() && config.is_none() {
                continue;
            }
            write!(text, ";{i},{}", stage.map_or(-1, i16::from)).unwrap();
            for value in pose.offset.into_iter().chain(pose.rotation) {
                write!(text, ",{value}").unwrap();
            }
            if let Some(c) = config {
                write!(
                    text,
                    ",{},{},{},{},{},{}",
                    c.crossfeed, c.solid, c.fuel, c.oxidizer, c.limit, c.priority
                )
                .unwrap();
            }
        }
        text
    }

    pub fn decode(text: &str) -> Result<Self, &'static str> {
        if text.len() > Self::MAX_SAVE_BYTES {
            return Err("Design too large");
        }
        let text = text.trim_end_matches(['\n', '\r']);
        if let Some((main, parked)) = text.split_once('\n') {
            if !main.starts_with("KSP4 ") {
                return Err(INVALID);
            }
            let mut craft = Self::decode_attached(main.trim_end_matches('\r'))?;
            craft.decode_floating(parked)?;
            craft.validate()?;
            Ok(craft)
        } else {
            Self::decode_attached(text)
        }
    }
    pub(super) fn decode_attached(text: &str) -> Result<Self, &'static str> {
        let craft = if let Some(data) = text.strip_prefix("KSP4 ") {
            let (count, records) = data.split_once(' ').ok_or(INVALID)?;
            let mut records = records.split(';');
            let mut craft = Self::read_design(records.next().ok_or(INVALID)?)?;
            craft.stage_count = number(Some(count))?;
            let mut seen = [false; MAX_PARTS];
            for record in records {
                let mut fields = record.split(',');
                let i: usize = number(fields.next())?;
                if i >= craft.logical_len() || seen[i] {
                    return Err(INVALID);
                }
                seen[i] = true;
                let action: i16 = number(fields.next())?;
                if action != -1 {
                    craft.set_action_stage(i, Some(action.try_into().map_err(|_| INVALID)?));
                }
                let mut pose = Pose::default();
                for v in pose.offset.iter_mut().chain(&mut pose.rotation) {
                    *v = number(fields.next())?;
                }
                if let Some(feed) = fields.next() {
                    craft.set_config(
                        i,
                        Config {
                            crossfeed: number(Some(feed))?,
                            solid: number(fields.next())?,
                            fuel: number(fields.next())?,
                            oxidizer: number(fields.next())?,
                            limit: number(fields.next())?,
                            priority: number(fields.next())?,
                        },
                    )?;
                    if fields.next().is_some() {
                        return Err(INVALID);
                    }
                }
                craft.set_pose(i, pose)?;
            }
            craft
        } else if let Some(data) = text.strip_prefix("KSP3 ") {
            Self::read_design(data)?
        } else if let Some(data) = text.strip_prefix("KSP2 ") {
            Self::migrate(data, 2)?
        } else if let Some(data) = text.strip_prefix("KSP1 ") {
            Self::migrate(data, 1)?
        } else {
            return Err("Unknown design format");
        };
        craft.validate()?;
        Ok(craft)
    }

    fn read_design(data: &str) -> Result<Self, &'static str> {
        // Bound physical part counts before allocating each stack. Empty
        // rails still consume one part for every symmetry copy.
        let mut remaining = MAX_PARTS;
        let mut pieces = |field: Option<&str>, copies: u8, rail: bool| {
            let data = match field {
                None | Some("") => return Err(INVALID),
                Some("-") => "",
                Some(s) => s,
            };
            let copies = usize::from(copies);
            let limit = (remaining / copies)
                .checked_sub(usize::from(rail))
                .ok_or(LIMIT)?;
            let stack = read_stack(data, limit, true)?;
            remaining -= (stack.len() + usize::from(rail)) * copies;
            Ok(stack)
        };
        let mut records = data.split(' ');
        let mut craft = Self {
            stack: pieces(records.next(), 1, false)?,
            ..Self::empty()
        };
        for record in records {
            let mut fields = record.split(',');
            let host = number(fields.next())?;
            let degrees = number(fields.next())?;
            let offset = number(fields.next())?;
            let copies = number(fields.next())?;
            if !SYMMETRY.contains(&copies) {
                return Err(INVALID);
            }
            let rail = match fields.next() {
                Some("0") => None,
                Some(code) => {
                    let mut bytes = code.as_bytes();
                    let part = read_code(&mut bytes)?;
                    if !part.rail() || !bytes.is_empty() {
                        return Err(INVALID);
                    }
                    Some(part)
                }
                None => return Err(INVALID),
            };
            let anchor = number(fields.next())?;
            let stack = pieces(fields.next(), copies, rail.is_some())?;
            if fields.next().is_some() || rail.is_none() && stack.is_empty() {
                return Err(INVALID);
            }
            craft.rings.push(Ring {
                host,
                degrees,
                offset,
                copies,
                rail,
                rail_pose: Pose::default(),
                rail_stage: None,
                rail_config: Config::default(),
                anchor,
                stack,
            });
        }
        Ok(craft)
    }

    fn migrate(data: &str, stride: usize) -> Result<Self, &'static str> {
        // Old saves contained at most 30 pieces. A flared separator becomes
        // two pieces with the original combined mass and height.
        if data.len() > 30 * stride {
            return Err(LIMIT);
        }
        if !data
            .bytes()
            .step_by(stride)
            .all(|code| matches!(code, b'A'..=b'H'))
        {
            return Err("Unrecognized part");
        }
        let old = read_stack(data, 30, stride == 2)?;
        let mut craft = Self::empty();
        let mut start = 0;
        for end in 1..=old.len() {
            if end < old.len() && old[end].part != Split {
                continue;
            }
            let stage = &old[start..end];
            let first = craft.stack.len();
            for &piece in stage {
                if piece.part == Booster {
                    continue;
                }
                craft.stack.push(piece);
                if piece.part == Split {
                    craft.stack.push(Piece {
                        part: Adapter,
                        ..piece
                    });
                }
            }
            for pair in stage.iter().filter(|p| p.part == Booster) {
                craft.migrate_pair(first, pair.turn)?;
            }
            start = end;
        }
        Ok(craft)
    }

    fn migrate_pair(&mut self, first: usize, turn: u8) -> Result<(), &'static str> {
        // Legacy pairs sat flush with the stage tail at +/-X. A core keeps
        // the original 2.42 m radius and clears wide parts. Within a diameter
        // choose the tank that least displaces the booster from the tail.
        let mut distance = -Booster.spec().height * 0.5;
        let mut best = None;
        for (i, piece) in self.stack.iter().enumerate().skip(first).rev() {
            let height = piece.part.spec().height;
            if piece.part.tank() {
                let desired = ((distance + height * 0.5) * 100.).round() as i16;
                let limit = (height * 50.) as i16 - 5;
                let offset = desired.clamp(-limit, limit);
                let candidate = (piece.part != Core, desired.abs_diff(offset), i, offset);
                best = Some(best.map_or(candidate, |prev| candidate.min(prev)));
            }
            distance += height;
        }
        let (_, _, host, offset) = best.ok_or("Legacy boosters need a tank in their stage")?;
        let degrees = (450 + 15 * u16::from(turn) - 15 * u16::from(self.stack[host].turn)) % 360;
        self.rings.push(Ring {
            host,
            degrees,
            offset,
            copies: 2,
            rail: None,
            rail_pose: Pose::default(),
            rail_stage: None,
            rail_config: Config::default(),
            anchor: 0,
            stack: vec![Piece::new(Booster)],
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_separator_and_booster_pair_keep_their_pose() {
        assert_eq!(Craft::decode("KSP1 ABCDEFGH\r\n"), Ok(Craft::default()));
        assert_eq!(Craft::decode("KSP2 AaBaCaDaEaFaGaHa"), Ok(Craft::default()));
        let craft = Craft::decode("KSP2 DdEcFxGbHa").unwrap();
        assert_eq!(
            craft.stack[1],
            Piece {
                turn: 2,
                ..Piece::new(Split)
            }
        );
        assert_eq!(
            craft.stack[2],
            Piece {
                turn: 2,
                ..Piece::new(Adapter)
            }
        );
        assert_eq!(craft.rings[0].degrees, 120);
        let report = craft.check();
        let booster = report
            .instances()
            .iter()
            .find(|v| v.part == Booster)
            .unwrap();
        assert!((booster.x - 2.42 * 105f32.to_radians().sin()).abs() < 1e-5);
        assert!((booster.bottom() - report.size.axial).abs() < 1e-5);
        let clamped = Craft::decode("KSP1 FBGD").unwrap();
        assert_eq!((clamped.rings[0].host, clamped.rings[0].offset), (0, 285));
        assert!(Craft::decode("KSP1 BDEG").is_err());
    }

    #[test]
    fn side_stacks_empty_rails_and_rotations_round_trip() {
        let design = "KSP3 FbHa 0,271,-41,4,1,1,AaBkDb 0,315,15,1,1,0,-";
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode(), design);
        assert_eq!(craft.count(), 19);
        for c in [Craft::default(), Craft::empty(), craft] {
            assert_eq!(Craft::decode(&c.encode()), Ok(c));
        }
    }

    #[test]
    fn reject_bad_codes_missing_hosts_and_invalid_attachments() {
        for bad in [
            "KSP1 I",
            "KSP2 Ay",
            "KSP2 AaF",
            "KSP3 Ga",
            "KSP3 ~",
            "KSP3 ~A",
            "KSP3 ~Z0a",
            "KSP3 ~FFa",
            "KSP3 ~FEa 0,0,0,1,B,0,-",
            "KSP3 ~FEa 0,0,0,1,~FFR,0,-",
            "KSP2 ~FEa",
            "KSP3 Fa 0,90,0,2,1,0,",
            "KSP3 Fa 1,90,0,2,1,0,-",
            "KSP3 Fa 0,360,0,2,1,0,-",
            "KSP3 Fa 0,90,-286,2,1,0,-",
            "KSP3 Fa 0,90,0,0,1,0,-",
            "KSP3 Fa 0,90,0,2,2,0,Ga",
            "KSP3 Fa 0,90,0,2,1,1,Ga",
            "KSP3 Fa 0,90,0,2,1,0,Ga,extra",
            "KSP3 Fa 0,90,0,2,0,0,Ga 0,90,0,2,0,0,Ga",
        ] {
            assert!(Craft::decode(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn limits_cover_file_bytes_and_symmetry_expansion() {
        let oversized = format!("KSP3 -{}", "\n".repeat(Craft::MAX_SAVE_BYTES));
        assert!(Craft::decode(&oversized).is_err());
        let max = format!("KSP3 {}", "Ba".repeat(MAX_PARTS));
        assert_eq!(Craft::decode(&max).unwrap().count(), MAX_PARTS);
        let excess = format!("KSP3 Fa 0,0,0,8,1,0,{}", "Ba".repeat(MAX_PARTS / 8 - 1));
        assert_eq!(Craft::decode(&excess), Err(LIMIT));
    }
}
