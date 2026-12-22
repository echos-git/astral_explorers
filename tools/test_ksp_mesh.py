"""Synthetic PartTools models exercise the offline reader without game files."""

from pathlib import Path
from struct import pack, unpack_from
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from ksp.config import parse
from ksp.mesh import read_model
from ksp.mu import Mu


def string(text):
    return bytes([len(text)]) + text.encode()


def words(*values):
    return pack(f"<{len(values)}I", *values)


def floats(*values):
    return pack(f"<{len(values)}f", *values)


def square(version=5, last_index=3):
    """Two materials sharing vertices, in a translated child with a scale clip."""
    def transform(name, x):
        pose = string(name) + floats(x, 0, 0, 0, 0, 0, 1, 1, 1, 1)
        return pose + (floats(1) if version < 3 else b"")

    data = words(76543, version) + string("test") + transform("root", 75)
    data += words(2, 1) + string("deploy") + bytes(28) + words(1)
    data += string("leaf") + string("m_LocalScale.x") + words(0, 0, 0, 2)
    data += floats(0, 1, 0, 0, 0) + floats(1, 4, 0, 0, 0) + string("") + bytes(1)
    data += words(0) + transform("leaf", 2)
    data += words(7, 13, 4, 2)
    data += words(14) + floats(0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0)
    data += words(15) + floats(0, 0, 1, 0, 1, 1, 0, 1)
    data += words(17) + floats(0, 0, 1) * 4
    data += words(19, 3, 0, 1, 2, 19, 3, 0, 2, last_index, 22)
    data += words(8) + bytes(2) + words(2, 0, 1, 1)
    data += words(10, 2)
    for slot in (0, 1):
        data += string("paint")
        if version < 4:
            data += words(1)
        else:
            data += string("diffuse") + words(1) + string("_MainTex") + words(4)
        data += words(slot) + floats(1, 2, 0, -0.5)
    data += words(12, 2) + string("body.mbm") + words(0) + string("tip.png") + words(0)
    return data


class MeshTests(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.cfg = self.root / "part.cfg"
        self.path = self.root / "test.mu"
        self.path.write_bytes(square())
        Image.new("RGB", (1, 1), "red").save(self.root / "body.dds")
        tip = Image.new("RGB", (1, 2), "green")
        tip.putpixel((0, 1), (0, 0, 255))
        tip.save(self.root / "replacement.png")

    def test_deployed_mesh_uvs_winding_and_texture_files(self):
        part = parse("""PART {
            rescaleFactor = 2
            MODEL {
                model = test
                position = 1,0,0
                texture = tip, replacement
            }
            MODULE {
                name = ModuleDeployableSolarPanel
                animationName = deploy
            }
        }""").node("PART")
        model = read_model(self.root, self.cfg, part)
        self.assertEqual(model.center, (10, 1, 0))
        self.assertEqual((model.width, model.height), (8, 2))
        output = self.root / "example.aem"
        model.write(output)
        data = output.read_bytes()
        self.assertEqual(unpack_from("<4sIII", data), (b"AEM1", 6, 6, 2))
        vertices = [unpack_from("<8fI", data, 16 + i * 36) for i in range(6)]
        self.assertEqual(vertices[0], (-4, -1, 0, 0, 0, -1, 0, -0.5, 1))
        self.assertEqual(vertices[1], (4, 1, 0, 0, 0, -1, 1, 1.5, 1))
        self.assertEqual(vertices[2][:3], (4, -1, 0))
        self.assertEqual([v[-1] for v in vertices], [1, 1, 1, 2, 2, 2])
        self.assertEqual(unpack_from("<6I", data, 16 + 6 * 36), tuple(range(6)))
        body, tip = unpack_from("<2I", data, len(data) - 8)
        for texture, channel in [(body, 0), (tip, 2)]:
            pixels = (self.root / f"{texture}.rgba").read_bytes()
            self.assertEqual(len(pixels), 512 * 512 * 4)
            self.assertEqual(pixels[channel], 255)

    def test_legacy_materials_radial_frame_and_default_scale(self):
        self.path.write_bytes(square(1))
        part = parse("""PART {
            mesh = old-name.mu
            texture = tip, replacement
            node_attach = 0,0,0,1,0,0
        }""").node("PART")
        model = read_model(self.root, self.cfg, part, radial=True)
        self.assertEqual((model.depth, model.height), (1.25, 1.25))
        self.assertEqual(model.center[2], -3.125)

    def test_collars_dont_add_to_stack_length_and_variant_overrides_albedo(self):
        part = parse("""PART {
            scale = 0.1
            rescaleFactor = 2
            node_stack_top = 0,9,0,0,1,0
            node_stack_bottom = 0,2,0,0,-1,0
            MODULE {
                name = ModulePartVariants
                baseVariant = next
                VARIANT {
                    name = next
                    TEXTURE { mainTextureURL = body }
                }
            }
        }""").node("PART")
        model = read_model(self.root, self.cfg, part)
        self.assertAlmostEqual(model.height, 1.4)
        self.assertAlmostEqual(model.center[1], 1.1)
        self.assertEqual(model.width, 2)
        self.assertEqual(model.textures, {self.root / "body.dds": 1})

    def test_rejects_truncation_bad_indices_and_external_paths(self):
        for data in (square()[:-1], square(last_index=4), words(76543, 6), bytes(8)):
            with self.assertRaises(ValueError):
                Mu(data)
        part = parse("PART { MODEL { model = ../outside } }").node("PART")
        with self.assertRaisesRegex(ValueError, "outside GameData"):
            read_model(self.root, self.cfg, part)
