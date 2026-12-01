// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 IDApTIK contributors
//! IDApTIK two-storey building generator (`idaptik-two-storey-building@1`).
//!
//! Lays the game's own authoritative Ghost Lobby scenario out over two storeys
//! joined by a lift, deterministically from a seed. Everything the game owns
//! (tuning, difficulty, scoring, actions, the actors' roles) is carried over
//! from the base scenario untouched; only the building's shape is generated.
//! The game's loader then validates the result exactly as it validates native
//! content. This works on the scenario's JSON, never on the game's Rust types:
//! UMS does not link the game runtime.
//!
//! The shape, and why each part is fixed or free:
//!
//! * **Ground floor**: kitchen and hall exactly as in the base (Billy arrives
//!   in the kitchen and patrols the hall: his entry point and patrol band are
//!   his, not the level's), then a **lift lobby**, then the **service exit**
//!   at the far end.
//! * **First floor**: the **office** (the USB and the vacuum), the
//!   **laundry** (the chute), and the **landing** the lift opens onto. The
//!   office stands left of the laundry because the vacuum's run goes that way.
//! * The **lift** stops in the lobby and on the landing, at the same distance
//!   from each storey's near end, so the shaft is one vertical line when the
//!   storeys are drawn stacked.
//! * Free, from the seed: room widths, where the shaft stands, every camera's
//!   sweep and phase, whether the laundry camera's feed is stale, hiding spots
//!   in the new and moved rooms, the USB's and chute's positions, which storey
//!   the car starts on and how long it takes.
//!
//! In the game, a storey is a stretch of its one world line; the first floor's
//! stretch is placed beyond the ground floor's with a gap, so nothing on one
//! storey can reach the other except through the lift.

use serde_json::{Map, Value, json};

/// The generator's id and version, as a profile source names it.
pub const GENERATOR_ID: &str = "idaptik-two-storey-building";
pub const GENERATOR_VERSION: &str = "1";

/// Ground floor's near end: the base scenario's.
const GROUND_LO: f64 = 20.0;
/// Clear world line between the two storeys' stretches.
const STOREY_GAP: f64 = 400.0;
/// How far from a lift stop the game lets you call the car (idaptik-core
/// `LIFT_REACH`, inclusive). UMS does not link the game, so it is restated here.
const LIFT_REACH: f64 = 24.0;
/// The lobby planter's hiding radius.
const PLANTER_RADIUS: f64 = 44.0;

/// SplitMix64: small, fast, fully specified, and the same on every platform.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A whole number of canvas units in `[lo, hi]`.
    fn whole(&mut self, lo: f64, hi: f64) -> f64 {
        (lo + self.unit() * (hi - lo)).round()
    }

    fn coin(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }
}

/// One generated room: its base fields (or new ones), placed at `x` with
/// width `w`.
fn room(base: Option<&Value>, id: &str, name: &str, x: f64, w: f64, fields: Value) -> Value {
    let mut out = base
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);
    out.insert("id".into(), json!(id));
    out.insert("name".into(), json!(name));
    out.insert("x".into(), json!(x));
    out.insert("w".into(), json!(w));
    if let Some(extra) = fields.as_object() {
        for (k, v) in extra {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Object(out)
}

fn find<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    list.as_array()?.iter().find(|v| v["id"] == id)
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key)?.as_f64()
}

/// Generate a two-storey building from the game's base scenario `base` and a
/// request `spec` (`{generator, version, seed, scenario_id, name}`).
pub fn generate(base: &Value, spec: &Value) -> Result<Value, Vec<String>> {
    let mut errors = Vec::new();
    if spec.get("generator").and_then(Value::as_str) != Some(GENERATOR_ID)
        || spec.get("version").and_then(Value::as_str) != Some(GENERATOR_VERSION)
    {
        errors.push(format!(
            "generate must name {GENERATOR_ID}@{GENERATOR_VERSION}"
        ));
    }
    let seed = spec.get("seed").and_then(Value::as_u64);
    if seed.is_none() {
        errors.push("generate.seed must be a whole number".into());
    }
    let scenario_id = spec.get("scenario_id").and_then(Value::as_str);
    let name = spec.get("name").and_then(Value::as_str);
    if scenario_id.is_none_or(str::is_empty) || name.is_none_or(str::is_empty) {
        errors.push("generate needs a scenario_id and a name".into());
    }
    let rooms = &base["rooms"];
    for id in ["kitchen", "hall", "office", "laundry", "exit"] {
        if find(rooms, id).is_none() {
            errors.push(format!("base scenario has no `{id}` room"));
        }
    }
    let kitchen = find(rooms, "kitchen");
    let hall = find(rooms, "hall");
    let kitchen_x = kitchen.and_then(|r| num(r, "x"));
    let kitchen_end = kitchen_x
        .zip(kitchen.and_then(|r| num(r, "w")))
        .map(|(x, w)| x + w);
    if kitchen_x != Some(GROUND_LO) || hall.and_then(|r| num(r, "x")) != kitchen_end {
        errors.push("base scenario's kitchen and hall must open the floor at x = 20".into());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let (seed, scenario_id, name) = (
        seed.unwrap_or(0),
        scenario_id.unwrap_or(""),
        name.unwrap_or(""),
    );
    let (kitchen, hall) = (
        kitchen.unwrap_or(&Value::Null),
        hall.unwrap_or(&Value::Null),
    );
    let mut rng = Rng(seed);

    // --- widths, and the shaft ---------------------------------------------
    let hall_end = num(hall, "x").unwrap_or(0.0) + num(hall, "w").unwrap_or(0.0);
    let office_w = rng.whole(260.0, 320.0);
    let laundry_w = rng.whole(230.0, 270.0);
    let landing_w = rng.whole(150.0, 210.0);
    let exit_w = rng.whole(200.0, 240.0);
    // The shaft, measured from each storey's near end: on the landing, at
    // least 50 in from its door and 60 short of its far wall.
    let landing_lo = office_w + laundry_w;
    let shaft = landing_lo + rng.whole(50.0, landing_w - 60.0);
    // The lobby runs from the hall to past the shaft.
    let lobby_x = hall_end;
    let lobby_w = ((GROUND_LO + shaft) - lobby_x + rng.whole(60.0, 120.0)).max(150.0);
    // The lobby planter goes on the hall side of the shaft when that side can
    // hold it clear of the stop (its hiding radius must not touch the lift's
    // reach); when the shaft stands too close to the hall, it goes beyond the
    // shaft instead, in a lobby made 80 wider for it. Every other seed builds
    // exactly what it built before.
    let stop_x = GROUND_LO + shaft;
    let planter_beyond = lobby_x + 40.0 >= stop_x - (PLANTER_RADIUS + LIFT_REACH);
    let lobby_w = if planter_beyond {
        lobby_w + 80.0
    } else {
        lobby_w
    };
    let exit_x = lobby_x + lobby_w;
    let ground_hi = exit_x + exit_w;
    let up = ground_hi + STOREY_GAP;
    let office_x = up;
    let laundry_x = office_x + office_w;
    let landing_x = laundry_x + laundry_w;
    let first_hi = landing_x + landing_w;

    // --- rooms ---------------------------------------------------------------
    let base_room = |id: &str| find(rooms, id);
    let new_rooms = vec![
        kitchen.clone(),
        hall.clone(),
        room(
            None,
            "lobby",
            "LIFT LOBBY",
            lobby_x,
            lobby_w,
            json!({"support": 0.78, "ping_support_bonus": 0.1, "sight_multiplier": 1.0, "lit": false}),
        ),
        room(
            base_room("exit"),
            "exit",
            "SERVICE EXIT",
            exit_x,
            exit_w,
            json!({}),
        ),
        room(
            base_room("office"),
            "office",
            "LIT OFFICE / USB TRAP",
            office_x,
            office_w,
            json!({}),
        ),
        room(
            base_room("laundry"),
            "laundry",
            "LAUNDRY / WARDROBE",
            laundry_x,
            laundry_w,
            json!({}),
        ),
        room(
            None,
            "landing",
            "FIRST-FLOOR LANDING",
            landing_x,
            landing_w,
            json!({"support": 0.6, "ping_support_bonus": 0.1, "sight_multiplier": 1.0, "lit": false}),
        ),
    ];

    // --- doors: every interior boundary on each storey ----------------------
    let base_doors = &base["doors"];
    let kitchen_door = find(base_doors, "D1")
        .cloned()
        .unwrap_or_else(|| json!({"id": "D1", "x": hall["x"], "label": "KITCHEN/HALL"}));
    let doors = vec![
        kitchen_door,
        json!({"id": "D2", "x": lobby_x, "label": "HALL/LOBBY"}),
        json!({"id": "D3", "x": exit_x, "label": "SERVICE EXIT"}),
        json!({"id": "D4", "x": laundry_x, "label": "OFFICE/LAUNDRY"}),
        json!({"id": "D5", "x": landing_x, "label": "LAUNDRY/LANDING"}),
    ];

    // --- cameras -------------------------------------------------------------
    let phase = |rng: &mut Rng| (rng.unit() * std::f64::consts::TAU * 10.0).round() / 10.0;
    let mut cameras: Vec<Value> = base["cameras"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["room"] == "hall")
        .cloned()
        .collect();
    let sweep = |rng: &mut Rng, id: &str, room: &str, x: f64, w: f64, stale: bool| {
        let lo = x + rng.whole(15.0, 30.0);
        let hi = x + w - rng.whole(12.0, 30.0);
        json!({
            "id": id, "room": room, "x": lo + rng.whole(10.0, 40.0),
            "range": [lo, hi], "phase": phase(rng), "stale": stale,
        })
    };
    cameras.push(sweep(
        &mut rng,
        "cam-lobby",
        "lobby",
        lobby_x,
        lobby_w,
        false,
    ));
    cameras.push(sweep(
        &mut rng,
        "cam-office",
        "office",
        office_x,
        office_w,
        false,
    ));
    let stale = rng.coin();
    cameras.push(sweep(
        &mut rng,
        "cam-laundry",
        "laundry",
        laundry_x,
        laundry_w,
        stale,
    ));

    // --- hiding spots --------------------------------------------------------
    let keep = |id: &str| find(&base["hide_spots"], id).cloned();
    let mut hide_spots: Vec<Value> = ["counter", "copier"]
        .iter()
        .filter_map(|id| keep(id))
        .collect();
    let spot = |rng: &mut Rng, id: &str, room: &str, x: f64, w: f64, r: f64, label: &str| json!({"id": id, "room": room, "x": x + rng.whole(70.0, w - 70.0), "radius": r, "label": label});
    hide_spots.push(spot(
        &mut rng,
        "crate",
        "exit",
        exit_x,
        exit_w,
        50.0,
        "delivery crate",
    ));
    hide_spots.push(spot(
        &mut rng,
        "desk",
        "office",
        office_x,
        office_w,
        62.0,
        "office desk",
    ));
    hide_spots.push(spot(
        &mut rng, "wardrobe", "laundry", laundry_x, laundry_w, 58.0, "wardrobe",
    ));
    // A planter in the lobby, clear of the shaft (see the lobby's width).
    let planter_x = if planter_beyond {
        rng.whole(stop_x + 80.0, lobby_x + lobby_w - 40.0)
    } else {
        rng.whole(lobby_x + 40.0, (stop_x - 80.0).max(lobby_x + 40.0))
    };
    hide_spots.push(json!({
        "id": "planter", "room": "lobby",
        "x": planter_x, "radius": PLANTER_RADIUS, "label": "lobby planter",
    }));

    // --- props and their spawn ranges ---------------------------------------
    let usb_x = office_x + 112.0;
    let usb_span = (office_w - 152.0).clamp(40.0, 112.0);
    let chute_x = laundry_x + rng.whole(110.0, laundry_w - 70.0);
    let mut props = base["props"].clone();
    props["usb"]["x"] = json!(usb_x);
    props["chute"]["x"] = json!(chute_x);
    props["vacuum"]["x"] = json!(office_x + 82.0);
    let mut spawn = base["spawn"].clone();
    spawn["usb_x"] = json!([usb_x, usb_span]);

    // --- storeys and the lift -----------------------------------------------
    let travel = (25.0 + rng.unit() * 15.0).round() / 10.0;
    let start = usize::from(rng.coin());
    let storeys = json!([
        {"id": "ground", "name": "Ground floor", "level": 0, "span": [GROUND_LO, ground_hi]},
        {"id": "first", "name": "First floor", "level": 1, "span": [up, first_hi]},
    ]);
    let lifts = json!([{
        "id": "main",
        "label": "Lift",
        "stops": [
            {"storey": "ground", "x": GROUND_LO + shaft},
            {"storey": "first", "x": up + shaft},
        ],
        "travel_time": travel,
        "start": start,
    }]);

    let mut out = base.clone();
    out["scenario_id"] = json!(scenario_id);
    out["name"] = json!(name);
    out["world"]["width"] = json!(first_hi);
    out["rooms"] = Value::Array(new_rooms);
    out["doors"] = Value::Array(doors);
    out["cameras"] = Value::Array(cameras);
    out["hide_spots"] = Value::Array(hide_spots);
    out["props"] = props;
    out["spawn"] = spawn;
    out["storeys"] = storeys;
    out["lifts"] = lifts;

    let problems = self_check(&out);
    if problems.is_empty() {
        Ok(out)
    } else {
        Err(problems)
    }
}

/// The generator's own invariants, checked before the game sees the result.
/// The game's loader is still the authority; this catches a generator bug
/// here, with a message about the generator, rather than there.
fn self_check(s: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let rooms = s["rooms"].as_array().cloned().unwrap_or_default();
    let storeys = s["storeys"].as_array().cloned().unwrap_or_default();
    let span = |st: &Value| {
        (
            st["span"][0].as_f64().unwrap_or(0.0),
            st["span"][1].as_f64().unwrap_or(0.0),
        )
    };
    for st in &storeys {
        let (lo, hi) = span(st);
        let mut on: Vec<(f64, f64)> = rooms
            .iter()
            .filter_map(|r| Some((num(r, "x")?, num(r, "w")?)))
            .filter(|(x, _)| *x >= lo && *x < hi)
            .collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut at = lo;
        for (x, w) in on {
            if x != at || w <= 0.0 {
                problems.push(format!("storey {} is not tiled at {at}", st["id"]));
            }
            at = x + w;
        }
        if at != hi {
            problems.push(format!("storey {} ends at {at}, not {hi}", st["id"]));
        }
    }
    let room_of = |x: f64| {
        rooms.iter().find(|r| {
            let (rx, rw) = (num(r, "x").unwrap_or(0.0), num(r, "w").unwrap_or(0.0));
            x >= rx && x < rx + rw
        })
    };
    for cam in s["cameras"].as_array().into_iter().flatten() {
        let (lo, hi) = (
            cam["range"][0].as_f64().unwrap_or(0.0),
            cam["range"][1].as_f64().unwrap_or(0.0),
        );
        let ok = room_of(lo)
            .zip(room_of(hi))
            .is_some_and(|(a, b)| a["id"] == cam["room"] && b["id"] == cam["room"]);
        if !ok || lo >= hi {
            problems.push(format!("camera {} sweeps outside its room", cam["id"]));
        }
    }
    for spot in s["hide_spots"].as_array().into_iter().flatten() {
        if room_of(num(spot, "x").unwrap_or(f64::NAN)).map(|r| &r["id"]) != Some(&spot["room"]) {
            problems.push(format!("hiding spot {} is outside its room", spot["id"]));
        }
    }
    let stops: Vec<f64> = s["lifts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|l| l["stops"].as_array().cloned().unwrap_or_default())
        .filter_map(|st| num(&st, "x"))
        .collect();
    for spot in s["hide_spots"].as_array().into_iter().flatten() {
        let (x, r) = (
            num(spot, "x").unwrap_or(f64::NAN),
            num(spot, "radius").unwrap_or(0.0),
        );
        if stops.iter().any(|stop| (x - stop).abs() <= r + LIFT_REACH) {
            problems.push(format!(
                "hiding spot {} reaches into a lift stop",
                spot["id"]
            ));
        }
    }
    for (prop, room) in [
        ("note", "kitchen"),
        ("usb", "office"),
        ("chute", "laundry"),
        ("vacuum", "office"),
    ] {
        let x = s["props"][prop]["x"].as_f64().unwrap_or(f64::NAN);
        if room_of(x).map(|r| &r["id"]) != Some(&json!(room)) {
            problems.push(format!("{prop} is not in the {room}"));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Value {
        // A minimal stand-in with the base scenario's geometry; the real base
        // is the game's fixture, exercised by the compiler's tests.
        json!({
            "scenario_id": "base", "name": "Base",
            "world": {"floor": 585.0, "room_offset": 14.0, "width": 1260.0},
            "rooms": [
                {"id": "kitchen", "name": "K", "x": 20.0, "w": 250.0, "support": 1.0, "ping_support_bonus": 0.0, "sight_multiplier": 1.0, "lit": false},
                {"id": "hall", "name": "H", "x": 270.0, "w": 240.0, "support": 0.84, "ping_support_bonus": 0.16, "sight_multiplier": 1.0, "lit": false},
                {"id": "office", "name": "O", "x": 510.0, "w": 285.0, "support": 0.34, "ping_support_bonus": 0.3, "sight_multiplier": 1.15, "lit": true},
                {"id": "laundry", "name": "L", "x": 795.0, "w": 245.0, "support": 0.5, "ping_support_bonus": 0.05, "sight_multiplier": 1.0, "lit": false},
                {"id": "exit", "name": "E", "x": 1040.0, "w": 220.0, "support": 0.69, "ping_support_bonus": 0.12, "sight_multiplier": 1.0, "lit": false}
            ],
            "doors": [{"id": "D1", "x": 270.0, "label": "KITCHEN/HALL"}],
            "cameras": [{"id": "cam-hall", "room": "hall", "x": 330.0, "range": [292.0, 495.0], "phase": 0.2, "stale": false}],
            "hide_spots": [
                {"id": "counter", "room": "kitchen", "x": 205.0, "radius": 58.0, "label": "c"},
                {"id": "copier", "room": "hall", "x": 404.0, "radius": 50.0, "label": "c"}
            ],
            "props": {"note": {"x": 92.0, "y": 539.0}, "usb": {"x": 622.0, "y": 569.0}, "chute": {"x": 946.0, "y": 495.0}, "vacuum": {"x": 592.0, "y": 568.0}},
            "spawn": {"note_x": [92.0, 78.0], "usb_x": [622.0, 112.0]}
        })
    }

    fn spec(seed: u64) -> Value {
        json!({"generator": GENERATOR_ID, "version": GENERATOR_VERSION, "seed": seed, "scenario_id": "two-storey", "name": "Two storeys"})
    }

    #[test]
    fn every_seed_builds_a_sound_two_storey_building() {
        for seed in 0..500 {
            let out =
                generate(&base(), &spec(seed)).unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
            assert_eq!(out["storeys"].as_array().map(Vec::len), Some(2));
            let stops = &out["lifts"][0]["stops"];
            let ground_lo = out["storeys"][0]["span"][0].as_f64().unwrap();
            let first_lo = out["storeys"][1]["span"][0].as_f64().unwrap();
            assert_eq!(
                stops[0]["x"].as_f64().unwrap() - ground_lo,
                stops[1]["x"].as_f64().unwrap() - first_lo,
                "seed {seed}: the shaft is one vertical line"
            );
        }
    }

    /// The planter's hiding radius and the lift's reach never touch: standing
    /// at the stop must not also hide you (98 of seeds 0..500 overlapped, and
    /// 2 more touched at one point, before the planter could go beyond the
    /// shaft).
    #[test]
    fn the_lobby_planter_is_clear_of_the_lift_on_every_seed() {
        let mut crowded = Vec::new();
        for seed in 0..500 {
            let Ok(out) = generate(&base(), &spec(seed)) else {
                crowded.push(seed);
                continue;
            };
            let stop = out["lifts"][0]["stops"][0]["x"].as_f64().unwrap();
            let planter = find(&out["hide_spots"], "planter").expect("a planter");
            let (x, r) = (num(planter, "x").unwrap(), num(planter, "radius").unwrap());
            // idaptik-core `LIFT_REACH` (24, inclusive), as the game checks it
            if (x - stop).abs() <= r + 24.0 {
                crowded.push(seed);
            }
        }
        assert!(
            crowded.is_empty(),
            "{} seeds crowd the lift, first {:?}",
            crowded.len(),
            &crowded[..crowded.len().min(8)]
        );
    }

    /// A seed whose hall side already held the planter clear builds what it
    /// built before (seed 7 is the profile's fixture `two-storey.ums.json`).
    #[test]
    fn a_seed_with_room_on_the_hall_side_keeps_its_building() {
        let out = generate(&base(), &spec(7)).expect("builds");
        assert_eq!(out["lifts"][0]["stops"][0]["x"], json!(627.0));
        assert_eq!(
            find(&out["hide_spots"], "planter").map(|p| p["x"].clone()),
            Some(json!(550.0))
        );
        assert_eq!(
            find(&out["rooms"], "lobby").map(|r| r["w"].clone()),
            Some(json!(192.0))
        );
    }

    #[test]
    fn the_same_seed_gives_the_same_building() {
        assert_eq!(generate(&base(), &spec(7)), generate(&base(), &spec(7)));
        assert_ne!(generate(&base(), &spec(7)), generate(&base(), &spec(8)));
    }

    #[test]
    fn billys_kitchen_and_hall_stay_where_he_knows_them() {
        let out = generate(&base(), &spec(3)).expect("builds");
        assert_eq!(out["rooms"][0], base()["rooms"][0]);
        assert_eq!(out["rooms"][1], base()["rooms"][1]);
    }

    #[test]
    fn a_request_for_another_generator_is_refused() {
        let mut bad = spec(1);
        bad["version"] = json!("2");
        assert!(generate(&base(), &bad).is_err());
    }
}
