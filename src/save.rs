// OpenTTD 16.0 uncompressed OTTN. Parse lengths, never search binary data for tags.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub network: Option<Network>,
    pub seed: u64,
    pub ticks: u64,
    pub calendar_day: u64,
    pub day_fraction: u64,
    pub towns: usize,
    pub industries: usize,
    pub city_sha256: String,
    pub indy_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Network {
    pub width: u64,
    pub height: u64,
    pub vehicle_rows: usize,
    pub road: usize,
    pub aircraft: usize,
    #[serde(default)]
    pub moving_road: usize,
    #[serde(default)]
    pub moving_aircraft: usize,
    pub stations: usize,
    pub orders: usize,
    pub cargo_packets: usize,
    pub vehicles_sha256: String,
}
fn take<'a>(s: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (a, b) = s.split_at_checked(n).context("truncated save")?;
    *s = b;
    Ok(a)
}
fn num(s: &mut &[u8], n: usize) -> Result<u64> {
    Ok(take(s, n)?.iter().fold(0, |v, &b| v << 8 | b as u64))
}
fn gamma(s: &mut &[u8]) -> Result<usize> {
    let b = num(s, 1)? as u8;
    let n = b.leading_ones() as usize;
    ensure!(n <= 4, "bad variable length");
    let hi = if n == 4 { 0 } else { b as usize & (127 >> n) };
    Ok(hi << (8 * n) | num(s, n)? as usize)
}
fn field(rows: &[&[u8]], name: &[u8]) -> Result<u64> {
    ensure!(rows.len() == 2, "expected one record");
    let (mut h, mut r) = (rows[0], rows[1]);
    loop {
        let t = num(&mut h, 1)? as usize;
        ensure!(t != 0, "field missing");
        let len = gamma(&mut h)?;
        let key = take(&mut h, len)?;
        if t == 26 {
            let len = gamma(&mut r)?;
            take(&mut r, len)?;
            continue;
        }
        ensure!((1..=8).contains(&t), "unsupported save column");
        let v = num(&mut r, 1 << ((t - 1) / 2))?;
        if key == name {
            return Ok(v);
        }
    }
}
pub fn parse(s: &[u8]) -> Result<State> {
    decode(s, None)
}

// Locate the string payload by walking the v368 DATE schema. Neither the
// string length nor any matching byte sequences elsewhere may be masked.
fn id_offset(bytes: &[u8], rows: &[&[u8]]) -> Result<usize> {
    ensure!(rows.len() == 2, "expected one DATE record");
    let (mut header, mut data) = (rows[0], rows[1]);
    loop {
        let ty = num(&mut header, 1)?;
        let n = gamma(&mut header)?;
        let key = take(&mut header, n)?;
        if ty == 26 {
            let len = gamma(&mut data)?;
            let payload = take(&mut data, len)?;
            if key == b"id" {
                ensure!(len == 32, "invalid DATE.id length");
                return Ok(payload.as_ptr() as usize - bytes.as_ptr() as usize);
            }
        } else {
            ensure!((1..=8).contains(&ty), "missing DATE.id");
            take(&mut data, 1 << ((ty - 1) / 2))?;
        }
    }
}

fn decode(bytes: &[u8], id: Option<&mut usize>) -> Result<State> {
    let mut s = bytes;
    ensure!(
        take(&mut s, 8)? == b"OTTN\x01\x70\0\0",
        "expected uncompressed v368"
    );
    let mut tables = BTreeMap::new();
    loop {
        let tag = take(&mut s, 4)?;
        if tag == [0; 4] {
            break;
        }
        let kind = num(&mut s, 1)? as usize;
        if kind & 15 == 0 {
            let len = (kind << 20) | num(&mut s, 3)? as usize;
            take(&mut s, len)?;
            continue;
        }
        ensure!((1..=4).contains(&kind), "unknown chunk type");
        let mut rows = vec![];
        loop {
            let n = gamma(&mut s)?;
            if n == 0 {
                break;
            }
            rows.push(take(&mut s, n - 1)?);
        }
        if kind == 3 || kind == 4 {
            ensure!(
                !rows.is_empty() && tables.insert(tag, rows).is_none(),
                "empty or duplicate table"
            );
        }
    }
    ensure!(s.is_empty(), "trailing data");
    let table = |k: &[u8]| tables.get(k).context("missing table");
    let date = table(b"DATE")?;
    if let Some(offset) = id {
        *offset = id_offset(bytes, date)?;
    }
    let city = &table(b"CITY")?[1..];
    let indy = &table(b"INDY")?[1..];
    let count = |rows: &[&[u8]]| rows.iter().filter(|r| !r.is_empty()).count();
    let network = if let Some(v) = tables.get(b"VEHS".as_slice()) {
        // v368 sparse table. Read the index, vehicle type and optional struct
        // markers before common.subtype. Effects and shadows are not vehicles.
        let (mut road, mut aircraft) = (0, 0);
        let (mut moving_road, mut moving_aircraft) = (0, 0);
        for &r in &v[1..] {
            let mut row = r;
            gamma(&mut row)?;
            let ty = num(&mut row, 1)?;
            if ty == 1 || ty == 3 {
                for _ in 0..ty {
                    ensure!(gamma(&mut row)? == 0, "unexpected vehicle branch");
                }
                ensure!(
                    gamma(&mut row)? == 1 && gamma(&mut row)? == 1,
                    "missing vehicle record"
                );
                let subtype = num(&mut row, 1)?;
                // Common.next, name, unit number, owner, tile, destination,
                // x/y/z, direction, sprite, engine and cur_speed (v368).
                take(&mut row, 4)?;
                let name_len = gamma(&mut row)?;
                take(&mut row, name_len)?;
                take(&mut row, 2 + 1 + 5 * 4 + 1 + 1 + 2)?;
                let moving = usize::from(num(&mut row, 2)? > 0);
                if ty == 1 && subtype & 1 != 0 {
                    moving_road += moving;
                    road += 1;
                }
                if ty == 3 && subtype < 4 {
                    moving_aircraft += moving;
                    aircraft += 1;
                }
            }
        }
        let records = |key: &[u8]| tables.get(key).map_or(0, |t| count(&t[1..]));
        Some(Network {
            width: field(table(b"MAPS")?, b"dim_x")?,
            height: field(table(b"MAPS")?, b"dim_y")?,
            vehicle_rows: v.len() - 1,
            road,
            aircraft,
            moving_road,
            moving_aircraft,
            stations: records(b"STNN"),
            orders: records(b"ORDL"),
            cargo_packets: records(b"CAPA"),
            vehicles_sha256: crate::digest(&v[1..].concat()),
        })
    } else {
        None
    };
    Ok(State {
        network,
        seed: field(table(b"PATS")?, b"game_creation.generation_seed")?,
        ticks: field(date, b"tick_counter")?,
        calendar_day: field(date, b"date")?,
        day_fraction: field(date, b"date_fract")?,
        towns: count(city),
        industries: count(indy),
        city_sha256: crate::digest(&city.concat()),
        indy_sha256: crate::digest(&indy.concat()),
    })
}
// The reference pair comes from independent Win64 FEX calibration saves.
// Require every contestant (including FEX) to match, regardless of run order.
pub fn validate(s: &State, ticks: u64) -> Result<()> {
    let (city, indy) = match ticks {
        10 => (
            "1b1811d1b7c68bb1ad23c6bcca4e9ef18115739a55dead4df38f2a7b656a3416",
            "4c3da4a7b4549b994ab9f7a35e4e5b2a03eae99403ae07c98fa691adfa6947ce",
        ),
        100 => (
            "0e4957996c43ead4e20939e8c69f5f0e59cf82778802aaa2a5d8879bb55f82f9",
            "48c47c3f1ec68aca72d5af7cc71e2c07eb249ec0649cd29ce3dcb91119fd69ed",
        ),
        _ => bail!("no reference for {ticks} ticks"),
    };
    ensure!(
        s.seed == 12345
            && s.ticks == 1280 + ticks
            && s.calendar_day == 712223 + ticks / 74
            && s.day_fraction == ticks % 74
            && s.towns == 2
            && s.industries == 10
            && s.city_sha256 == city
            && s.indy_sha256 == indy,
        "save differs from reference at {ticks} ticks"
    );
    Ok(())
}

pub const BUSY: &str = "c93a0071e99559d9f8946bb9cbc8aa6f3a247df2b096c32d979c7322884ac807";
pub fn reference(t: u64) -> Result<String> {
    Ok(match t {
        10 => "4d652610a83d670e916d41914b6e16988245f261084d21dccbd3a12210d366a5",
        20 => "6966b4f7c4df29b9cc018029a0975ca7c475126bfd6cb6c6b21468b7ba16c27b",
        200 => "f9cbd8e43b498455f57c3092468d8eea6e8a39fb72a5b57cfade1573125152ea",
        500 => "42914d48ddb1bb770cfab6a8dfceb85c8b023c591eb10c83ca6acaf4fd76b9ff",
        5000 => "255f677161d63a7c6f57fa7b7fbceabc8fede6e63341d632c51f7a18e756995d",
        _ => return crate::hash(format!(".cache/reference-games/{t}.sav")),
    }
    .into())
}
pub fn check_busy(s: &crate::Sample, t: u64) -> Result<()> {
    let state = s.save.as_ref().context("missing state")?;
    let n = state.network.as_ref().context("missing VEHS")?;
    ensure!(
        state.ticks.checked_sub(10280) == Some(t)
            && n.road > 0
            && n.aircraft > 0
            && n.stations > 0
            && state.towns > 0
            && state.industries > 0,
        "inactive or wrong tick"
    );
    ensure!(
        s.save_sha256.as_deref() == Some(reference(t)?.as_str()),
        "full save differs at {t} ticks"
    );
    Ok(())
}

// The replay starts from the pinned fixture and retains its game ID.
// Restore just those bytes to keep the independent SHA-256 oracle usable.
fn canonical(mut bytes: Vec<u8>) -> Result<(State, Vec<u8>)> {
    let mut offset = 0;
    let state = decode(&bytes, Some(&mut offset))?;
    bytes[offset..offset + 32].copy_from_slice(b"642F2FF04E842D2706A9C463ECF3A0DE");
    Ok((state, bytes))
}

#[derive(Default)]
pub struct NativeOracle(BTreeMap<u64, (State, Vec<u8>)>);
impl NativeOracle {
    pub fn verify(
        &mut self,
        sample: &mut crate::Sample,
        ticks: u64,
        raw: Vec<u8>,
        native_probe: bool,
    ) -> Result<()> {
        let (state, bytes) = canonical(raw)?;
        sample.canonical_sha256 = Some(crate::digest(&bytes));
        sample.save = Some(state.clone());
        if native_probe {
            check_long(sample, ticks)?;
            self.0.insert(ticks, (state, bytes));
        } else {
            let (expected, reference) = self
                .0
                .get(&ticks)
                .context("missing verified Native ARM64 exit save")?;
            ensure!(
                &state == expected && &bytes == reference,
                "Native ARM64 save mismatch at {ticks} ticks"
            );
        }
        Ok(())
    }
}

pub fn check_long(sample: &crate::Sample, t: u64) -> Result<()> {
    let s = sample.save.as_ref().context("missing state")?;
    let n = s.network.as_ref().context("missing VEHS")?;
    ensure!(
        t <= i32::MAX as u64
            && s.ticks == 10280 + t
            && s.calendar_day == 715996 + (46 + t) / 74
            && s.day_fraction == (46 + t) % 74
            && s.seed == 12345
            && s.towns > 0
            && s.industries > 0
            && n.road > 0
            && n.aircraft > 0
            && n.stations > 0
            && n.vehicle_rows > 0,
        "inactive network or wrong calendar/tick at {t}"
    );
    ensure!(
        sample.canonical_sha256.as_deref() == Some(&reference(t)?),
        "full save differs outside DATE.id at {t} ticks"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arbitrary_tick_oracle_masks_only_the_id() {
        let fixture = include_bytes!("../fixtures/openttd/busy-network.sav");
        for ticks in [50000u64, 100000, 123457] {
            let mut bytes = fixture.to_vec();
            let mut id = 0;
            decode(&bytes, Some(&mut id)).unwrap();
            // The pinned v368 DATE record starts 44 bytes before the ID.
            let start = id - 44;
            bytes[start..start + 4]
                .copy_from_slice(&((715996 + (46 + ticks) / 74) as u32).to_be_bytes());
            bytes[start + 4..start + 6]
                .copy_from_slice(&(((46 + ticks) % 74) as u16).to_be_bytes());
            bytes[start + 6..start + 14].copy_from_slice(&(10280 + ticks).to_be_bytes());
            let (state, reference) = canonical(bytes.clone()).unwrap();
            assert_eq!(state.ticks, 10280 + ticks);
            let mut oracle = NativeOracle(BTreeMap::from([(ticks, (state, reference))]));
            let mut sample = crate::Sample::default();
            bytes[id..id + 32].fill(b'F');
            oracle
                .verify(&mut sample, ticks, bytes.clone(), false)
                .unwrap();
            assert!(
                oracle
                    .verify(&mut sample, ticks + 1, bytes.clone(), false)
                    .is_err()
            );
            for i in [start, start + 5, start + 13, id - 1, id + 32] {
                let mut bad = bytes.clone();
                bad[i] ^= 1;
                assert!(oracle.verify(&mut sample, ticks, bad, false).is_err());
            }
            oracle
                .0
                .get_mut(&ticks)
                .unwrap()
                .0
                .network
                .as_mut()
                .unwrap()
                .vehicles_sha256
                .clear();
            assert!(oracle.verify(&mut sample, ticks, bytes, false).is_err());
        }
    }
    #[test]
    fn live_network_excludes_effects_and_aircraft_parts() {
        let bytes = include_bytes!("../fixtures/openttd/busy-network.sav");
        assert_eq!(crate::digest(bytes), BUSY);
        let state = parse(bytes).unwrap();
        let n = state.network.unwrap();
        assert_eq!((n.moving_road, n.moving_aircraft), (32, 18));
        assert_eq!(
            (
                n.width,
                n.height,
                state.ticks,
                state.towns,
                state.industries
            ),
            (128, 128, 10280, 13, 11)
        );
        assert_eq!(
            (
                n.vehicle_rows,
                n.road,
                n.aircraft,
                n.stations,
                n.orders,
                n.cargo_packets
            ),
            (118, 36, 20, 34, 56, 159)
        );
    }
    fn fixture() -> Vec<u8> {
        let mut out = b"OTTN\x01\x70\0\0".to_vec();
        fn table(out: &mut Vec<u8>, tag: &[u8], rows: &[&[u8]]) {
            out.extend(tag);
            out.push(3);
            for row in rows {
                out.push(row.len() as u8 + 1);
                out.extend(*row);
            }
            out.push(0);
        }
        table(
            &mut out,
            b"DATE",
            &[
                b"\x05\x04date\x04\x0adate_fract\x08\x0ctick_counter\0",
                b"\0\x0a\xde\x1f\0\x0a\0\0\0\0\0\0\x05\x0a",
            ],
        );
        table(
            &mut out,
            b"PATS",
            &[
                b"\x1a\x01s\x06\x1dgame_creation.generation_seed\0",
                b"\x01Z\0\0\x30\x39",
            ],
        );
        table(&mut out, b"CITY", &[b"\0", b"a", b"", b"b"]);
        table(&mut out, b"INDY", &[b"\0", b"test"]);
        out.extend([0; 4]);
        out
    }
    #[test]
    fn chunk_boundaries_and_truncation() {
        let f = fixture();
        let state = parse(&f).unwrap();
        assert_eq!(
            (
                state.seed,
                state.ticks,
                state.calendar_day,
                state.day_fraction,
                state.towns,
                state.industries
            ),
            (12345, 1290, 712223, 10, 2, 1)
        );
        for end in 0..f.len() {
            assert!(parse(&f[..end]).is_err());
        }
        assert!(validate(&state, 10).is_err());
        assert!(gamma(&mut &[0xff][..]).is_err());
        assert_eq!(gamma(&mut &[0x81, 0x23][..]).unwrap(), 291);
    }
    #[test]
    fn wrong_state_never_qualifies() {
        let mut state = parse(&fixture()).unwrap();
        state.industries = 10;
        state.city_sha256 =
            "1b1811d1b7c68bb1ad23c6bcca4e9ef18115739a55dead4df38f2a7b656a3416".into();
        state.indy_sha256 =
            "4c3da4a7b4549b994ab9f7a35e4e5b2a03eae99403ae07c98fa691adfa6947ce".into();
        validate(&state, 10).unwrap();
        assert!(validate(&state, 100).is_err());
        for i in 0..8 {
            let mut v = state.clone();
            match i {
                0 => v.seed += 1,
                1 => v.ticks += 1,
                2 => v.calendar_day += 1,
                3 => v.day_fraction += 1,
                4 => v.towns -= 1,
                5 => v.industries -= 1,
                6 => v.city_sha256.clear(),
                _ => v.indy_sha256.clear(),
            }
            assert!(validate(&v, 10).is_err());
        }
    }
}
