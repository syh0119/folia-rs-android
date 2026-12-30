use super::{
    mood::{Arms, Eyes, Pose},
    pet::{Doing, Trick::*},
    scene::round,
};
pub fn perform(mut p: Pose, trick: Option<Doing>, hands: bool) -> Pose {
    let Some(d) = trick else { return p };
    p.dip = 0;
    p.step = 0;
    if !d.on() {
        if d.id == SwingLegs && p.low < 2 {
            p.low = 1
        }
        if p.low > 0 {
            p.air = 0
        }
        return p;
    }
    let c = d.clock;
    let cycle = |per: f64, n: i32| (c / per).floor() as i32 % n;
    let original = p.arms;
    match d.id {
        Stretch => {
            p.arms = Arms::Up;
            p.eyes = Eyes::Closed;
            p.mouth = d.age > d.length * 0.35 && d.age < d.length * 0.7
        }
        Yawn => {
            p.arms = Arms::Mouth;
            p.eyes = Eyes::Closed;
            p.mouth = c % 2.2 < 1.6
        }
        SwingLegs => {
            p.low = 2;
            p.kick = cycle(0.4, 2) * 2 - 1;
            p.gaze = Some([0, 1, 0, -1][cycle(1.6, 4) as usize])
        }
        LookAround => {
            p.gaze = Some([-1, -1, 0, 1, 1, 0][cycle(0.6, 6) as usize]);
            p.up = cycle(1.8, 3) == 2
        }
        Scratch => {
            p.arms = Arms::Head;
            p.side = cycle(0.15, 2);
            if cycle(1., 3) == 1 {
                p.eyes = Eyes::Closed
            }
        }
        RubEyes => {
            p.arms = Arms::Eyes;
            p.side = cycle(0.2, 2);
            p.eyes = Eyes::Closed
        }
        Doze => {
            p.eyes = Eyes::Closed;
            p.dip = i32::from((c * 1.4).sin() > 0.2);
            p.arms = Arms::Hold
        }
        Read => {
            p.arms = Arms::Hold;
            p.eyes = Eyes::Down
        }
        Drink => {
            if hands && c % 2.6 > 1.5 {
                p.arms = Arms::Mouth;
                p.eyes = Eyes::Closed
            } else {
                p.arms = Arms::Hold
            }
        }
        Hum => {
            if cycle(1.2, 3) != 0 {
                p.eyes = Eyes::Closed
            }
            p.mouth = cycle(0.5, 2) == 1;
            p.gaze = Some(cycle(0.8, 2) * 2 - 1)
        }
        Bubbles => {
            p.mouth = c % 1.4 < 0.4;
            p.up = true
        }
        Yoyo => {
            p.arms = Arms::Out;
            p.eyes = Eyes::Down;
            p.side = cycle(0.45, 2)
        }
        Juggle => {
            p.arms = Arms::Hold;
            p.up = true
        }
        PaperPlane => {
            if c < 0.9 {
                p.arms = Arms::Hold;
                p.eyes = Eyes::Down
            } else {
                p.gaze = Some(1);
                if c < 1.4 {
                    p.arms = Arms::Out
                } else {
                    p.up = true
                }
            }
        }
        Butterfly => {
            let hop = c % 1.8 > 1.3;
            p.gaze = Some(if (c * 2. + d.variant * 6.).sin() > 0. {
                1
            } else {
                -1
            });
            p.up = true;
            p.air = p.air.max(i32::from(hop));
            p.arms = if hop { Arms::Up } else { Arms::Down }
        }
        KickStone => {
            if c > 0.8 && c < 1.15 {
                p.kick = 1;
                p.step = 3
            } else if c < 0.8 {
                p.eyes = Eyes::Down
            }
            p.gaze = Some(1)
        }
        Tinker => {
            p.arms = if c % 1.2 < 0.7 { Arms::Out } else { Arms::Down };
            p.gaze = Some(1)
        }
        Spin => {
            p.flip = cycle(0.2, 2) == 1;
            p.air = p.air.max(cycle(0.4, 2))
        }
        Umbrella => {
            p.arms = Arms::Head;
            p.side = 0;
            p.up = true
        }
        Stargaze | MoonGaze => p.up = true,
        SmellFlower => {
            p.arms = Arms::Mouth;
            if c > 0.6 {
                p.eyes = Eyes::Closed
            }
        }
        PetCat => {
            p.arms = if c % 1. < 0.6 { Arms::Low } else { Arms::Out };
            p.eyes = Eyes::Down;
            p.gaze = Some(1)
        }
        CatchSnow => {
            p.arms = Arms::Out;
            p.up = c % 2. < 1.2;
            if !p.up {
                p.eyes = Eyes::Down
            }
        }
        Kite => {
            p.arms = Arms::Up;
            p.up = true;
            p.gaze = Some(1);
            p.side = cycle(0.7, 2)
        }
        HeartHands => {
            p.arms = Arms::Chest;
            p.eyes = Eyes::Closed
        }
        Sunglasses => {
            p.gaze = Some(0);
            p.up = false
        }
        BirdOnHead => {
            p.up = true;
            p.gaze = Some(cycle(1.5, 2))
        }
        Fireflies => {
            p.gaze = Some(round((c * 1.3 + d.variant * 6.).sin()));
            p.up = (c * 1.3).cos() > 0.
        }
        Fish => {
            p.arms = Arms::Hold;
            if c % 1.6 < 0.8 {
                p.eyes = Eyes::Down
            }
        }
        WaveBye => {
            p.arms = Arms::Wave;
            p.side = cycle(0.3, 2)
        }
    }
    if !hands {
        p.arms = original
    }
    if p.low > 0 {
        p.air = 0;
        p.dip = 0
    }
    p
}
