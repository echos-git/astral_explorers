// Catalogue order determines the tiles in the assembly bay. Codes are permanent
// save identifiers. Mass in kg, dimensions in m, thrust in N, Isp in s,
// temperature in K, impact work in J and wall placement in cm.
catalog! {
    Capsule(b'A') {
        profile: Pod, height: 3.25, width: 2.65, dry: 690.,
        label: "Aster", title: "Aster pod", kind: "Command / bottom node",
        impact: 450_000., heat_limit: 1800., face_cd: 0.145,
    }
    Tank(b'B') {
        profile: Tank { banded: false }, height: 3.45, width: 2.65,
        label: "T-22", title: "T-22 tank", kind: "Fuel / nodes + surface",
        dry: 440., fuel: 2200., impact: 300_000., heat_limit: 850.,
    }
    Gear(b'C') {
        profile: Legs, height: 0.65, width: 2.65, dry: 150., impact: 270_000.,
        label: "Gear", title: "Landing gear", kind: "Deployable / stack",
    }
    Engine(b'D') {
        profile: Engine { cluster: false }, height: 1.65, width: 2.65,
        label: "Pico", title: "Pico engine", kind: "Vacuum / top node",
        dry: 520., thrust: 65_000., isp: 330., crush_depth: 0.55,
        impact: 115_000., heat_limit: 1450.,
    }
    Split(b'E') {
        profile: Separator, height: 0.40, width: 2.65, dry: 65., impact: 90_000.,
        label: "Stack dec.", title: "Stack decoupler", kind: "Stage break / straight",
    }
    Core(b'F') {
        profile: Tank { banded: true }, height: 5.8, width: 3.4, wall_offset_cm: 152,
        label: "T-145", title: "T-145 tank", kind: "Fuel / nodes + surface",
        dry: 740., fuel: 14_500., impact: 1_200_000., heat_limit: 850.,
    }
    Booster(b'G') {
        profile: Booster, solid: true, height: 6.86, width: 1.42,
        label: "Solid booster", title: "Side booster", kind: "Motor / surface or rail",
        booster_titles: Some(&["Liquid booster", "Solid booster (SRB)"]),
        dry: 400., fuel: 4500., thrust: 130_000., isp: 335., crush_depth: 0.4,
        impact: 240_000., heat_limit: 1450., face_cd: 0.12, side_cd: 0.48,
    }
    Main(b'H') {
        profile: Engine { cluster: true }, fins: true, height: 2.05, width: 3.4,
        label: "Atlas", title: "Atlas engine", kind: "Lift / top node",
        dry: 800., thrust: 360_000., isp: 335., crush_depth: 0.55,
        impact: 850_000., heat_limit: 1450.,
    }
    Adapter(b'I') {
        profile: Adapter { top_width: 2.65 }, height: 0.8, width: 3.4,
        label: "Adaptor", title: "Stack adaptor", kind: "2.65 to 3.40 m / fixed",
        dry: 95., impact: 90_000., face_cd: 0.12,
    }
    Radial(b'1') {
        profile: Rail, height: 1.6, width: 0.58, dry: 45., impact: 90_000.,
        label: "Radial dec.", title: "Radial decoupler", kind: "Drop rail / tank surface",
    }

    // Exercise data-only additions without changing the playable selection.
    #[cfg(test)]
    TestTank(0xFE) {
        profile: Tank { banded: false }, height: 2., width: 2.,
        label: "Test", title: "Test tank", kind: "Fuel",
        dry: 250., fuel: 1100., impact: 175_000., heat_limit: 925.,
    }
    #[cfg(test)]
    TestRail(0xFF) {
        profile: Rail, height: 1.25, width: 0.5,
        label: "Test rail", title: "Test rail", kind: "Drop rail",
        dry: 25., impact: 80_000.,
    }
}
