"""Read the static render hierarchy and albedo references of KSP 1 PartTools files."""

from dataclasses import dataclass, field
from struct import iter_unpack, unpack_from


@dataclass
class Geometry:
    positions: list = field(default_factory=list)
    normals: list = field(default_factory=list)
    uv: list = field(default_factory=list)
    groups: list = field(default_factory=list)


@dataclass
class Transform:
    name: str
    position: tuple
    rotation: tuple
    scale: tuple
    children: list = field(default_factory=list)
    mesh: Geometry | None = None
    materials: tuple = ()
    tag: str = ""


class Mu:
    """Little-endian stream with nested transforms and tagged components."""

    def __init__(self, data: bytes, deploy=()):
        self.data = memoryview(data)
        self.offset = 0
        if self.integer() != 76543:
            raise ValueError("not a PartTools model")
        self.version = self.integer()
        if self.version > 5:
            raise ValueError(f"unsupported .mu version {self.version}")
        self.string()  # model name
        self.materials = []
        self.textures = []
        self.deploy = deploy
        self.endpoints = []
        self.root = self.transform(0)
        # Bake an extended solar array once. The game uses static panels.
        for node, path, field, value in self.endpoints:
            for step in path.split("/") if path else ():
                node = next((c for c in node.children if c.name == step), None)
                if node is None:
                    break
            if node is None:
                continue
            name, _, axis = field.partition(".")
            attribute = {"m_LocalPosition": "position", "m_LocalRotation": "rotation",
                         "m_LocalScale": "scale"}.get(name)
            if attribute and axis in ("x", "y", "z", "w"):
                vector = list(getattr(node, attribute))
                index = "xyzw".index(axis)
                if index < len(vector):
                    vector[index] = value
                    setattr(node, attribute, tuple(vector))

    def take(self, size):
        end = self.offset + size
        if end > len(self.data):
            raise ValueError(f"truncated .mu record at {self.offset}")
        start, self.offset = self.offset, end
        return self.data[start:end]

    def integer(self):
        return unpack_from("<I", self.take(4))[0]

    def string(self):
        size = 0
        for shift in range(0, 35, 7):
            byte = self.take(1)[0]
            size |= (byte & 127) << shift
            if byte < 128:
                return bytes(self.take(size)).decode("utf-8")
        raise ValueError("bad .mu string length")

    def material(self):
        self.string()  # material name
        if self.version < 4:
            # Legacy shader IDs determine the layout. The diffuse slot is first.
            shader = self.integer()
            lengths = {1: 20, 2: 40, 3: 40, 4: 60, 5: 56, 6: 76, 7: 96,
                       8: 24, 9: 44, 10: 20, 11: 44, 13: 36}
            if shader not in lengths:
                raise ValueError(f"unsupported legacy shader {shader}")
            return unpack_from("<i4f", self.take(lengths[shader]))

        self.string()  # shader name
        albedo = None
        for _ in range(self.integer()):
            name, kind = self.string(), self.integer()
            if kind == 4:
                slot = unpack_from("<i4f", self.take(20))
                if name == "_MainTex":
                    albedo = slot
            elif kind < 4:
                self.take(16 if kind <= 1 else 4)
            else:
                raise ValueError(f"unknown material property {kind}")
        return albedo

    def geometry(self):
        if self.integer() != 13:
            raise ValueError("missing .mu mesh")
        count = self.integer()
        groups = self.integer()
        geom = Geometry()
        while True:
            tag = self.integer()
            if tag == 14:
                geom.positions = list(iter_unpack("<3f", self.take(12 * count)))
            elif tag == 15:
                geom.uv = list(iter_unpack("<2f", self.take(8 * count)))
            elif tag == 17:
                geom.normals = list(iter_unpack("<3f", self.take(12 * count)))
            elif tag == 19:
                size = self.integer()
                if size % 3:
                    raise ValueError("partial triangle")
                triangles = list(iter_unpack("<3I", self.take(4 * size)))
                if any(max(t) >= count for t in triangles):
                    raise ValueError("mesh index out of bounds")
                geom.groups.append(triangles)
            elif tag == 21:
                self.take(64 * self.integer())  # bind poses
            elif tag in (16, 18, 20, 32):
                # UV2, tangents, skin weights and vertex colors
                self.take({16: 8, 18: 16, 20: 32, 32: 4}[tag] * count)
            elif tag == 22:
                if len(geom.positions) != count or len(geom.groups) != groups:
                    raise ValueError("incomplete .mu mesh")
                return geom
            else:
                raise ValueError(f"unknown mesh tag {tag}")

    def animation(self, node):
        for _ in range(self.integer()):
            clip = self.string()
            self.take(28)  # bounds and wrap mode
            for _ in range(self.integer()):
                path = self.string()
                field = self.string()
                self.take(12)  # type and wrap modes
                keys = self.take(20 * self.integer())  # scalar keys including tangents
                if keys and clip in self.deploy:
                    value, = unpack_from("<f", keys, len(keys) - 16)
                    self.endpoints.append((node, path, field, value))
        self.string()  # default clip
        self.take(1)

    def transform(self, depth):
        if depth > 128:
            raise ValueError(".mu hierarchy too deep")
        name = self.string()
        values = unpack_from("<10f", self.take(40))
        if self.version < 3:
            self.take(4)
        node = Transform(name, values[:3], values[3:7], values[7:])
        while self.offset < len(self.data):
            tag = self.integer()
            if tag == 0:
                node.children.append(self.transform(depth + 1))
            elif tag == 1 and depth:
                return node
            elif tag == 2:
                self.animation(node)
            elif tag in (3, 25):  # mesh collider
                self.take(1 if tag == 3 else 2)
                self.geometry()
            elif tag in (4, 5, 6, 26, 27, 28):  # primitive collider, with optional trigger
                self.take((16, 24, 24)[tag - (26 if tag >= 26 else 4)] + int(tag >= 26))
            elif tag == 7:
                node.mesh = self.geometry()
            elif tag == 8:
                if self.version:
                    self.take(2)  # shadow flags
                node.materials = tuple(i for (i,) in iter_unpack("<I", self.take(4 * self.integer())))
            elif tag == 10:
                self.materials.extend(self.material() for _ in range(self.integer()))
            elif tag == 12:
                for _ in range(self.integer()):
                    self.textures.append(self.string())
                    self.take(4)
            elif tag == 23:
                self.take(36 if self.version > 1 else 32)  # light
            elif tag == 29:
                self.take(76)  # wheel collider
            elif tag == 30:
                self.take(41)  # camera
            elif tag == 9:
                self.take(4 * self.integer() + 29)
                for _ in range(self.integer()):
                    self.string()
                self.geometry()
            elif tag == 24:
                node.tag = self.string()
                self.take(4)  # layer
            else:
                raise ValueError(f"unsupported .mu object tag {tag}")
        if depth:
            raise ValueError("unclosed .mu child")
        return node
