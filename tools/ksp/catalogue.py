"""Map stock KSP capabilities into the Astral Explorers part catalogue."""

from collections import Counter, defaultdict
import math
import re
import unicodedata
import zlib

from .config import Node


class Unsupported(Exception):
    """A readable part without a usable counterpart in the simulation."""


def number(node, key, default=None, *, allow_zero=False):
    raw = node.get(key, default)
    if raw is None:
        raise ValueError(f"missing {key}")
    value = float(raw)
    if not math.isfinite(value) or value < 0 or (value == 0 and not allow_zero):
        raise ValueError(f"invalid {key} = {raw}")
    return value


def ec_rate(module, kind="RESOURCE"):
    return sum(number(resource, "rate") for resource in module.nodes(kind)
               if resource.get("name") == "ElectricCharge")


def isp_ratings(motor):
    curve = motor.node("atmosphereCurve")
    points = {}
    for key in curve.all("key") if curve else ():
        values = [float(field) for field in key.split()]
        if len(values) not in (2, 4):
            raise ValueError(f"expected pressure, Isp and optional tangent pair in atmosphereCurve: {key}")
        pressure, isp, *tangents = values
        if not math.isfinite(pressure) or pressure < 0 or pressure in points:
            raise ValueError(f"invalid or duplicate atmosphereCurve pressure: {pressure}")
        if not math.isfinite(isp) or isp <= 0:
            raise ValueError(f"invalid Isp at {pressure:g} atm")
        if not all(map(math.isfinite, tangents)):
            raise ValueError(f"invalid Isp tangents at {pressure:g} atm")
        points[pressure] = values
    if 0 not in points:
        raise ValueError("missing vacuum Isp in atmosphereCurve")
    ratings = {"isp": points[0][1]}
    if 1 in points:
        ratings["isp_sea_level"] = points[1][1]
    # Keep missing tangents distinct from explicit zero slopes.
    ratings["isp_curve"] = [points[p] for p in sorted(points)]
    return ratings


def title_for(part, titles):
    name = part.get("name")
    title = part.get("title", name)
    if title.startswith("#"):
        title = titles.get(title, name)
    ascii_text = unicodedata.normalize("NFKD", title).encode("ascii", "ignore").decode()
    return " ".join(ascii_text.split()) or name


def tile_label(title):
    """Prefer a quoted nickname or model number to a clipped manufacturer name."""
    if len(title) <= 13:
        return title
    if match := re.search(r"""["']([^"']{1,13})["']""", title):
        return match[1]
    words = title.split()
    for word in words:
        if 3 <= len(word) <= 13 and "-" in word and any(c.isdigit() for c in word):
            return word
    if len(words[0]) > 11:
        return words[-1][:13]
    prefix = words[0]
    for word in words[1:]:
        if len(prefix) + 1 + len(word) > 13:
            break
        prefix += " " + word
    return prefix


def distinguish_labels(parts):
    """Fit the distinguishing size or variant word on otherwise identical tiles."""
    groups = defaultdict(list)
    for part in parts:
        groups[part["label"]].append(part)
    for label, group in groups.items():
        if len(group) == 1:
            continue
        counts = Counter(word for part in group for word in set(part["title"].split()))
        for part in group:
            variant = next((w for w in part["title"].split() if counts[w] == 1), None)
            if variant:
                words = label.split()
                while words and len(" ".join(words + [variant])) > 13:
                    words.pop()
                part["label"] = " ".join(words + [variant])[:13]


def equipment(fields, modules, resources, notes):
    if battery := resources.get("ElectricCharge"):
        capacity = number(battery, "maxAmount")
        amount = number(battery, "amount", capacity, allow_zero=True)
        if amount > capacity:
            raise ValueError("ElectricCharge exceeds capacity")
        fields.update(capacity=capacity, charge=amount)
    if wheel := modules.get("ModuleReactionWheel"):
        limits = [number(wheel, axis + "Torque") for axis in ("Pitch", "Yaw", "Roll")]
        if limits[0] != limits[1]:
            notes.append("using the smaller pitch and yaw limit for both transverse axes")
        draw = ec_rate(wheel)
        if not draw:
            raise ValueError("missing wheel power draw")
        fields.update(torque=1000 * min(limits[:2]), roll_torque=1000 * limits[2],
                      wheel_drain=draw)
    if panel := modules.get("ModuleDeployableSolarPanel"):
        if panel.get("resourceName", "ElectricCharge") != "ElectricCharge":
            raise Unsupported("non-electric panel")
        fields.update(solar=number(panel, "chargeRate"))
    if generator := modules.get("ModuleGenerator"):
        output = ec_rate(generator, "OUTPUT_RESOURCE")
        if generator.nodes("INPUT_RESOURCE") or not output:
            raise Unsupported("generator needs inputs or produces another resource")
        fields.update(generator=output)
    if chute := modules.get("ModuleParachute"):
        # Scale the drag parameter by pack mass relative to a 100 kg main
        # canopy. KSP does not supply an effective area in square metres.
        fields.update(chute_area=number(chute, "fullyDeployedDrag") * fields["dry"] / 100,
                      deploy_altitude=number(chute, "deployAltitude"),
                      min_pressure=number(chute, "minAirPressureToOpen", allow_zero=True))


LIQUID = {"LiquidFuel", "Oxidizer"}
MOTORS = {"ModuleEngines", "ModuleEnginesFX", "ModuleRCSFX"}
# Preserve the editor tab independently of the physics profile. For example,
# the escape tower is a solid motor in Utility and the Vernor is in Control.
CATEGORIES = {
    "pods": "pods",
    "fueltank": "fuel_tanks",
    "engine": "engines",
    "control": "control",
    "structural": "structural",
    "coupling": "coupling",
    "aero": "aerodynamics",
    "electrical": "electrical",
    "utility": "utility",
}


def propulsion(part, fields, modules, resources, radial, notes):
    motors = [m for m in part.nodes("MODULE") if m.get("name") in MOTORS]
    for motor in motors:
        propellants = {n.get("name") for n in motor.nodes("PROPELLANT")}
        if propellants == LIQUID or propellants == {"SolidFuel"}:
            break
    else:
        raise Unsupported("requires unsupported propellant or engine")
    if len(motors) > 1:
        notes.append("only compatible rocket mode available")
    jet = motor.get("name") == "ModuleRCSFX"
    thrust = number(motor, "thrusterPower" if jet else "maxThrust")
    fields.update(thrust=1000 * thrust, **isp_ratings(motor))
    if alternator := modules.get("ModuleAlternator"):
        fields.update(alternator=ec_rate(alternator))
    if jet:
        return "jet", "RCS"
    if propellants == {"SolidFuel"}:
        if "SolidFuel" not in resources:
            raise Unsupported("solid motor without local solid fuel")
        fields.update(solid=True, fuel=7.5 * number(resources["SolidFuel"], "amount"))
        return "booster", "Solid booster"
    if radial or "fuel" in fields:
        return "booster", "Radial engine"
    return "engine", "Liquid engine"


def classify(category, part, fields, modules, resources, radial, notes):
    for module in ("ModuleResourceConverter", "ModuleResourceHarvester", "LaunchClamp",
                   "CModuleStrut", "KerbalSeat", "ModuleKerbalSeat", "ModuleDynamicNodes"):
        if module in modules:
            raise Unsupported(f"unsupported {module}")
    crew = int(part.get("CrewCapacity", "0"))
    if not 0 <= crew <= 65535:
        raise ValueError("crew capacity outside range")
    equipment(fields, modules, resources, notes)
    if LIQUID <= resources.keys():
        # Both stock liquid propellants weigh 5 kg per resource unit.
        fuel = number(resources["LiquidFuel"], "amount")
        oxidizer = number(resources["Oxidizer"], "amount")
        if abs(fuel / (fuel + oxidizer) - 0.45) > 0.001:
            notes.append("stored mixture normalized to 45:55")
        fields["fuel"] = 5 * (fuel + oxidizer)
    if crew or "ModuleCommand" in modules:
        if crew:
            fields["crew"] = crew
            if "ModuleCommand" not in modules:
                fields["cabin"] = True
                kind = "Crew cabin"
            else:
                kind = "Command"
        else:
            draw = ec_rate(modules["ModuleCommand"])
            if not draw:
                raise ValueError("missing probe power draw")
            fields.update(probe=True, drain=draw)
            kind = "Probe"
        return ("tank" if "fuel" in fields else "module"), kind
    # Legacy Propulsion covers tanks as well as engines. Keep a liquid tank's
    # main inventory when it also contains an auxiliary separation motor.
    if category in {"fueltank", "propulsion"} and "fuel" in fields:
        if modules.keys() & MOTORS:
            notes.append("auxiliary separation motor omitted")
        return "tank", "Liquid tank"
    if category in {"engine", "propulsion", "control", "utility"} and modules.keys() & MOTORS:
        return propulsion(part, fields, modules, resources, radial, notes)
    if category in {"coupling", "structural"} and (
            modules.keys() & {"ModuleDecouple", "ModuleAnchoredDecoupler"}):
        return ("rail", "Drop rail") if radial else ("separator", "Stack decoupler")
    for key, kind in (("chute_area", "Parachute"), ("torque", "Reaction wheel"),
                      ("solar", "Solar panel"), ("generator", "Generator"),
                      ("capacity", "Battery")):
        if key in fields:
            return "module", kind
    if category == "structural":
        if sum(k.startswith("node_stack_") for k, _ in part.values) > 2:
            notes.append("additional stack sockets omitted")
        return "module", "Structure"
    if category == "aero" and not (modules.keys() & {
        "ModuleLiftingSurface", "ModuleControlSurface", "ModuleAeroSurface",
        "ModuleResourceIntake"
    }):
        return "module", "Aero shell"
    raise Unsupported(f"no supported {category} function")


def definition(part: Node, titles: dict[str, str]):
    """Return TOML fields, whether to align a wall model, and conversion notes."""
    category = part.get("category", "none").lower()
    if category not in CATEGORIES and category != "propulsion":
        raise Unsupported(f"excluded category {category}")
    if part.get("TechHidden", "").lower() == "true":
        raise Unsupported("hidden part")
    name = part.get("name")
    if not name:
        raise ValueError("unnamed part")
    # Stable across installation locations, scan order and optional expansion packs.
    code = 256 + zlib.crc32(name.encode()) % 65280
    title = title_for(part, titles)
    fields = dict(name="Ksp" + re.sub("[^0-9A-Za-z_]", "_", name) + f"_{code}",
                  code=code, label=tile_label(title), title=title,
                  dry=1000 * number(part, "mass"))
    modules = {m.get("name"): m for m in part.nodes("MODULE")}
    resources = {r.get("name"): r for r in part.nodes("RESOURCE")}
    rules = part.get("attachRules", "1,0").replace(" ", "").split(",")
    radial = rules[:2] == ["0", "1"]
    notes = []
    shape, kind = classify(category, part, fields, modules, resources, radial, notes)
    if category == "propulsion":
        category = "fueltank" if shape == "tank" else "engine"
    fields["category"] = CATEGORIES[category]
    if shape in {"booster", "jet", "rail"}:
        radial = True
    fields["profile"] = dict(shape=shape)
    if shape == "module":
        fields["profile"]["radial"] = radial
    consumed = {"ElectricCharge"}
    if fields.get("solid"):
        consumed.add("SolidFuel")
    elif "fuel" in fields:
        consumed.update(LIQUID)
    for resource in sorted(set(resources) - consumed):
        notes.append(f"{resource} inventory omitted")
    # Dry kinetic energy at the configured crash speed.
    fields.update(kind=kind + (" / surface" if radial else " / stack"),
                  heat_limit=number(part, "maxTemp", 1100),
                  impact=0.5 * fields["dry"] * number(part, "crashTolerance", 7) ** 2)
    if fields["heat_limit"] <= 288:
        raise ValueError("maxTemp must exceed ambient temperature")
    return fields, radial, notes
