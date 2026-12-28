//! What has been learned: some five thousand numbers in decibels, a small
//! network that knows what they leave out, and a name. All of it fits into
//! sixteen kilobytes, and travels inside the project.
//!
//! Four things make a sound, and they are added up (in decibels):
//!
//! - the **map**: for this note, played with this force, how strong is each
//!   harmonic, and how much noise is there in each band;
//! - the **body**: what stays where it is while the notes go up and down.
//!   Wood, a tube, a mouth. When the pitch trembles the harmonics slide over
//!   it, and that is half of what makes a violin shimmer;
//! - the **net**: 1944 weights that look at how the note is going (just
//!   begun? swelling?) and correct the other two;
//! - the **life**: how much each harmonic wanders when nobody asks it to.

use crate::dsp::gesture::GESTURE;

/// Harmonics are looked at one by one up to the sixteenth, in groups beyond.
pub const NODES: usize = 28;
/// Bands of noise.
pub const BANDS: usize = 20;
pub const OUT: usize = NODES + BANDS;
/// Harmonics at most.
pub const HARMS: usize = 160;
/// The map: so many pitches, so many degrees of force.
pub const PITCHES: usize = 16;
pub const FORCES: usize = 6;
/// The body, in steps of a quarter tone from [`BODY_FROM`] (log2 of Hz) up.
pub const BODY: usize = 206;
pub const BODY_FROM: f32 = 5.78;
pub const BODY_STEPS: f32 = 24.0;
/// Harmonics whose place in the wave is remembered.
pub const PHASES: usize = 64;

pub const NET_IN: usize = 2 + GESTURE;
pub const NET_HID: usize = 24;
/// Weights in the net.
pub const NET_SIZE: usize = NET_HID * (NET_IN + 1) + NET_HID * (NET_HID + 1) + OUT * (NET_HID + 1);
/// One unit at the end of the net is this many decibels.
pub const NET_UNIT: f32 = 6.0;

/// Which harmonic a node stands for.
pub const NODE_AT: [f32; NODES] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 19.4, 23.5, 28.5, 34.5, 41.8, 50.7, 61.4, 74.4, 90.2, 109.3, 132.4, 160.0];
/// Middle of a band of noise, in Hz.
pub const BAND_AT: [f32; BANDS] = [120.0, 180.0, 260.0, 370.0, 500.0, 660.0, 860.0, 1100.0, 1400.0, 1800.0, 2300.0, 2900.0, 3700.0, 4700.0, 5900.0, 7400.0, 9200.0, 11_500.0, 14_300.0, 17_800.0];

/// Between which two nodes a harmonic lies, and how far along.
#[derive(Clone, Copy, Default)]
pub struct Between {
    pub node: u8,
    pub part: f32,
}

/// For every harmonic from the first.
pub fn between() -> [Between; HARMS] {
    std::array::from_fn(|i| {
        let k = (i + 1) as f32;
        let node = NODE_AT.iter().rposition(|n| *n <= k).unwrap_or(0).min(NODES - 2);
        let (a, b) = (NODE_AT[node].log2(), NODE_AT[node + 1].log2());
        Between { node: node as u8, part: (k.log2() - a) / (b - a) }
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    /// One note at a time, and it could be followed.
    #[default]
    Notes,
    /// Chords, drums, rain: what was learned is a colour.
    Colour,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Net(pub Vec<f32>);

impl Default for Net {
    fn default() -> Self {
        Self(vec![0.0; NET_SIZE])
    }
}

#[inline(always)]
pub fn bent(x: f32) -> f32 {
    x / (1.0 + x.abs())
}

/// One layer: `n` numbers in, `M` out, weights by column so that the sum can
/// be done several at a time.
#[inline(always)]
pub fn layer<const N: usize, const M: usize>(w: &[f32], x: &[f32; N]) -> [f32; M] {
    let mut y = [0.0f32; M];
    y.copy_from_slice(&w[N * M..N * M + M]);
    for (x, col) in x.iter().zip(w.chunks_exact(M)) {
        for (y, w) in y.iter_mut().zip(col) {
            *y += x * w;
        }
    }
    y
}

/// Where the three layers begin.
pub const LAYER2: usize = NET_HID * (NET_IN + 1);
pub const LAYER3: usize = LAYER2 + NET_HID * (NET_HID + 1);

impl Net {
    #[inline]
    pub fn run(&self, x: &[f32; NET_IN]) -> [f32; OUT] {
        let w = &self.0[..NET_SIZE];
        let a = layer::<NET_IN, NET_HID>(w, x).map(bent);
        let b = layer::<NET_HID, NET_HID>(&w[LAYER2..], &a).map(bent);
        layer::<NET_HID, OUT>(&w[LAYER3..], &b)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    pub name: String,
    pub kind: Kind,
    /// Pitches of the first and last column of the map, and the middle of
    /// what was heard (log2 of Hz).
    pub low: f32,
    pub high: f32,
    pub mid: f32,
    /// Loudness at force 0 and 1, in dB.
    pub soft: f32,
    pub hard: f32,
    /// Force with which it was usually played.
    pub usual: f32,
    /// `[pitch][force][out]`
    pub map: Vec<f32>,
    pub body: Vec<f32>,
    pub net: Option<Net>,
    pub life: [f32; NODES],
    pub phase: [f32; PHASES],
    /// Noise without a note.
    pub breath: [f32; BANDS],
    /// How much of every corner of the map was really heard, 0 to 1.
    pub cover: [f32; PITCHES * FORCES],
    /// Seconds of it that were of use.
    pub heard: f32,
    /// By how many dB map and map with net miss what they had not seen.
    pub miss_map: f32,
    pub miss_net: f32,
}

impl Default for Model {
    /// Nobody in particular: a soft sawtooth.
    fn default() -> Self {
        let mut map = vec![0.0; PITCHES * FORCES * OUT];
        for cell in map.chunks_exact_mut(OUT) {
            for (v, k) in cell.iter_mut().zip(NODE_AT) {
                *v = -2.0 - 9.0 * k.log2();
            }
            cell[NODES..].fill(-90.0);
        }
        Self {
            name: String::new(),
            kind: Kind::Notes,
            low: 6.8,
            high: 9.8,
            mid: 8.3,
            soft: -45.0,
            hard: -15.0,
            usual: 0.7,
            map,
            body: vec![0.0; BODY],
            net: None,
            life: [0.0; NODES],
            phase: [0.0; PHASES],
            breath: [-50.0; BANDS],
            cover: [0.0; PITCHES * FORCES],
            heard: 0.0,
            miss_map: 0.0,
            miss_net: 0.0,
        }
    }
}

/// Four corners of the map around a point, and what each of them counts.
#[inline]
pub fn corners(col: f32, row: f32) -> [(usize, f32); 4] {
    let (col, row) = (col.clamp(0.0, PITCHES as f32 - 1.001), row.clamp(0.0, FORCES as f32 - 1.001));
    let (c, r) = (col as usize, row as usize);
    let (u, v) = (col - c as f32, row - r as f32);
    let i = c * FORCES + r;
    [(i, (1.0 - u) * (1.0 - v)), (i + 1, (1.0 - u) * v), (i + FORCES, u * (1.0 - v)), (i + FORCES + 1, u * v)]
}

impl Model {
    /// Column of the map for a pitch.
    #[inline]
    pub fn column(&self, oct: f32) -> f32 {
        (oct - self.low) / (self.high - self.low) * (PITCHES - 1) as f32
    }

    pub fn force_of(&self, loud: f32) -> f32 {
        (loud - self.soft) / (self.hard - self.soft)
    }

    /// What the net is told.
    #[inline]
    pub fn senses(&self, oct: f32, force: f32, gesture: &[f32; GESTURE]) -> [f32; NET_IN] {
        let mut x = [0.0; NET_IN];
        x[0] = ((oct - self.mid) / (0.5 * (self.high - self.low)).max(0.25)).clamp(-1.25, 1.25);
        x[1] = (2.0 * force - 1.0).clamp(-1.25, 1.25);
        x[2..].copy_from_slice(gesture);
        x
    }

    /// Harmonics (without the body) and noise, in dB, for a note.
    #[inline]
    pub fn look(&self, oct: f32, force: f32, gesture: &[f32; GESTURE], refine: f32, out: &mut [f32; OUT]) {
        self.look_map(oct, force, out);
        if let Some(net) = self.net.as_ref().filter(|_| refine > 0.0) {
            let y = net.run(&self.senses(oct, force, gesture));
            for (o, y) in out.iter_mut().zip(y) {
                *o += refine * (NET_UNIT * y).clamp(-24.0, 18.0);
            }
        }
    }

    #[inline]
    pub fn look_map(&self, oct: f32, force: f32, out: &mut [f32; OUT]) {
        *out = [0.0; OUT];
        for (i, w) in corners(self.column(oct), force * (FORCES - 1) as f32) {
            let cell = &self.map[i * OUT..(i + 1) * OUT];
            for (o, c) in out.iter_mut().zip(cell) {
                *o += w * c;
            }
        }
    }

    /// The body at a frequency (log2 of Hz), in dB.
    #[inline(always)]
    pub fn body_at(&self, oct: f32) -> f32 {
        let x = ((oct - BODY_FROM) * BODY_STEPS).clamp(0.0, BODY as f32 - 1.01);
        let i = x as usize;
        let f = x - i as f32;
        self.body[i] + (self.body[i + 1] - self.body[i]) * f
    }

    // -----------------------------------------------------------------------
    // On paper
    // -----------------------------------------------------------------------

    pub fn write(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(16_000);
        o.extend_from_slice(MAGIC);
        o.push(1);
        o.push(u8::from(self.kind == Kind::Colour) | u8::from(self.net.is_some()) << 1);
        let name = self.name.as_bytes();
        let n = (0..=name.len().min(120)).rev().find(|n| self.name.is_char_boundary(*n)).unwrap_or(0);
        o.push(n as u8);
        o.extend_from_slice(&name[..n]);
        for v in [self.low, self.high, self.mid, self.soft, self.hard, self.usual, self.heard, self.miss_map, self.miss_net] {
            o.extend_from_slice(&v.to_le_bytes());
        }
        let mut put = |v: &[f32], unit: f32| v.iter().for_each(|v| o.extend_from_slice(&((v / unit).round().clamp(-32_767.0, 32_767.0) as i16).to_le_bytes()));
        put(&self.map, 0.01);
        put(&self.body, 0.01);
        put(&self.life, 0.01);
        put(&self.phase, 0.0001);
        put(&self.breath, 0.01);
        put(&self.cover, 0.001);
        if let Some(net) = &self.net {
            put(&net.0, 0.0005);
        }
        o
    }

    /// Reads what [`Self::write`] has written. Anything else is refused.
    pub fn read(b: &[u8]) -> Option<Self> {
        let mut r = Reader(b);
        if r.take(4)? != MAGIC || r.take(1)?[0] != 1 {
            return None;
        }
        let flags = r.take(1)?[0];
        let n = usize::from(r.take(1)?[0]);
        let name = String::from_utf8(r.take(n)?.to_vec()).ok()?;
        let mut f = [0.0f32; 9];
        for f in &mut f {
            *f = f32::from_le_bytes(r.take(4)?.try_into().ok()?);
            if !f.is_finite() || f.abs() > 1e6 {
                return None;
            }
        }
        let [low, high, mid, soft, hard, usual, heard, miss_map, miss_net] = f;
        if !(4.0..13.0).contains(&low) || high - low < 0.1 || high > 16.0 || !(4.0..13.5).contains(&mid) || hard - soft < 1.0 || !(0.0..=1.0).contains(&usual) {
            return None;
        }
        let map = r.numbers(PITCHES * FORCES * OUT, 0.01)?;
        let body = r.numbers(BODY, 0.01)?;
        let life = r.numbers(NODES, 0.01)?.try_into().ok()?;
        let phase = r.numbers(PHASES, 0.0001)?.try_into().ok()?;
        let breath = r.numbers(BANDS, 0.01)?.try_into().ok()?;
        let cover = r.numbers(PITCHES * FORCES, 0.001)?.try_into().ok()?;
        let net = if flags & 2 != 0 { Some(Net(r.numbers(NET_SIZE, 0.0005)?)) } else { None };
        Some(Self { name, kind: if flags & 1 != 0 { Kind::Colour } else { Kind::Notes }, low, high, mid, soft, hard, usual, map, body, net, life, phase, breath, cover, heard, miss_map, miss_net })
    }
}

const MAGIC: &[u8; 4] = b"TNBU";

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn numbers(&mut self, n: usize, unit: f32) -> Option<Vec<f32>> {
        Some(self.take(2 * n)?.chunks_exact(2).map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) * unit).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_can_be_written_down() {
        let mut m = Model { name: "Violin, André’s".into(), net: Some(Net::default()), heard: 12.5, ..Model::default() };
        m.net.as_mut().unwrap().0[7] = 0.25;
        m.map[100] = -33.33;
        let b = m.write();
        assert!(b.len() < 16_384, "{} bytes", b.len());
        let r = Model::read(&b).expect("read");
        assert_eq!((r.name.as_str(), r.heard), (m.name.as_str(), 12.5));
        assert!((r.map[100] + 33.33).abs() < 0.006 && (r.net.as_ref().unwrap().0[7] - 0.25).abs() < 1e-3);
        assert_eq!(Model::read(&r.write()).unwrap(), r);
        // Cut short anywhere, or something else entirely.
        for n in 0..b.len() {
            assert!(Model::read(&b[..n]).is_none());
        }
        assert!(Model::read(b"RIFF....WAVE").is_none());
        let mut bad = b.clone();
        bad[8 + m.name.len()..][..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Model::read(&bad).is_none());
        assert_eq!(NET_SIZE, 1944);
    }

    #[test]
    fn every_harmonic_lies_between_two_nodes() {
        for (i, b) in between().iter().enumerate() {
            assert!((-1e-4..=1.0001).contains(&b.part), "harmonic {}: {}", i + 1, b.part);
        }
    }
}
