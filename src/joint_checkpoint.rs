//! KMF joint state. Installed ratings, axes of the second socket and steering
//! hardware come from the scene. A yielded mount can move the first socket.
//! Constraint row numbers refer to one trial solve and never cross a restart.
use super::super::{Drive, Joint, JointKind, Reaction, SKIN, Spring, Stops, Transmitted};
use super::{MotionError, MotionError::*, Reader, vector, write};

pub(super) const BYTES: usize = 2 * 8 + 6 + 16 * 8 + 9 * 24;

fn kind(j: &Joint) -> u8 {
    match j.kind {
        JointKind::Hinge => 0,
        JointKind::Slider => 1,
        JointKind::Wheel { .. } => 2,
    }
}

pub(super) fn save(out: &mut Vec<u8>, j: &Joint, load: &Reaction) -> Result<(), MotionError> {
    for id in j.pair {
        out.extend_from_slice(&(id as u64).to_le_bytes());
    }
    let (mode, command) = match j.drive {
        Drive::Off => (0, 0.),
        Drive::Effort(x) => (1, x),
        Drive::Rate(x) => (2, x),
    };
    let (rack, steering) = match j.steering {
        None => (0, [0.; 3]),
        Some(s) => (
            1 + u8::from(s.target.is_some()),
            [s.angle, s.work, s.target.unwrap_or_default()],
        ),
    };
    out.extend_from_slice(&[
        kind(j),
        j.attached as u8,
        mode,
        j.spring.is_some() as u8,
        j.stops.is_some() as u8,
        rack,
    ]);
    write(
        out,
        &[
            command,
            j.motor_work,
            j.effort,
            j.travel,
            j.rotation,
            j.stop_loss,
            j.damping_loss,
            j.release_loss,
        ],
    )?;
    write(out, &j.spring.map_or([0.; 3], |s| [s.rest, s.k, s.damping]))?;
    write(out, &j.stops.map_or([0.; 2], |s| [s.low, s.high]))?;
    write(out, &steering)?;
    let socket = j.sockets[0];
    for v in [socket.local, socket.axis, socket.guide] {
        vector(out, v)?;
    }
    for r in [load.support, load.impact] {
        for v in [r.push, r.angular[0], r.angular[1]] {
            vector(out, v)?;
        }
    }
    Ok(())
}

pub(super) fn read(r: &mut Reader<'_>, mut j: Joint) -> Result<(Joint, Reaction), MotionError> {
    for id in j.pair {
        if u64::from_le_bytes(r.take()?) != id as u64 {
            return Err(WrongScene);
        }
    }
    if r.take()? != [kind(&j)] {
        return Err(WrongScene);
    }
    j.attached = r.flag()?;
    let [mode] = r.take()?;
    let spring = r.flag()?;
    let stops = r.flag()?;
    let [rack] = r.take()?;
    let command = r.value()?;
    j.drive = match mode {
        0 if command == 0. => Drive::Off,
        1 => Drive::Effort(command),
        2 => Drive::Rate(command),
        _ => return Err(Format),
    };
    j.motor_work = r.value()?;
    j.effort = r.value()?;
    j.travel = r.value()?;
    j.rotation = r.value()?;
    j.stop_loss = r.value()?;
    j.damping_loss = r.value()?;
    j.release_loss = r.value()?;
    if j.damping_loss < 0. || j.release_loss < 0. {
        return Err(InvalidState);
    }

    // Release removes the spring and stops. A rewind may reinstate both.
    let (rest, k, damping) = (r.value()?, r.value()?, r.value()?);
    j.spring = match spring {
        true if j.attached && k > 0. && damping >= 0. => Some(Spring {
            rest,
            k,
            damping,
            row: 0,
        }),
        false if [rest, k, damping] == [0.; 3] => None,
        _ => return Err(InvalidState),
    };
    let (low, high) = (r.value()?, r.value()?);
    j.stops = match stops {
        true if j.attached && high - low > 2. * SKIN => Some(Stops { low, high, row: 0 }),
        false if [low, high] == [0.; 2] => None,
        _ => return Err(InvalidState),
    };

    let (angle, work, target) = (r.value()?, r.value()?, r.value()?);
    match &mut j.steering {
        None if rack == 0 && [angle, work, target] == [0.; 3] => {}
        Some(s) if rack == 1 || rack == 2 => {
            s.angle = angle;
            s.work = work;
            s.target = match rack {
                1 if target == 0. => None,
                2 if target.abs() <= 1.4 => Some(target),
                _ => return Err(InvalidState),
            };
            s.row = 0;
        }
        _ => return Err(WrongScene),
    }
    let s = &mut j.sockets[0];
    s.local = r.vector()?;
    s.axis = r.vector()?;
    s.guide = r.vector()?;
    if (s.axis.dot(s.axis) - 1.).abs() > 1e-8
        || (s.guide.dot(s.guide) - 1.).abs() > 1e-8
        || s.axis.dot(s.guide).abs() > 1e-8
    {
        return Err(InvalidState);
    }
    j.motor_row = None;
    j.span = [0; 2];
    let mut load = || -> Result<_, MotionError> {
        Ok(Transmitted {
            push: r.vector()?,
            angular: [r.vector()?, r.vector()?],
        })
    };
    Ok((
        j,
        Reaction {
            support: load()?,
            impact: load()?,
        },
    ))
}
