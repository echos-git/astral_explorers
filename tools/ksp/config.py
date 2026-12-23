"""Read stock KSP ConfigNodes, preserving repeated fields, modules and keys."""

from dataclasses import dataclass, field
import re


@dataclass
class Node:
    name: str
    values: list[tuple[str, str]] = field(default_factory=list)
    children: list["Node"] = field(default_factory=list)

    def get(self, key, default=None):
        return next((v for k, v in self.values if k == key), default)

    def all(self, key):
        return [v for k, v in self.values if k == key]

    def nodes(self, name):
        return [node for node in self.children if node.name == name]

    def node(self, name):
        return next((node for node in self.children if node.name == name), None)


def base_variant_index(module: Node) -> int:
    # Fall back to index zero when a stock file omits baseVariant or still
    # uses an older name for the first variant.
    base = module.get("baseVariant")
    return next((i for i, v in enumerate(module.nodes("VARIANT"))
                 if base and v.get("name") == base), 0)


def parse(text: str) -> Node:
    """Return a synthetic root. A file may contain multiple PART records."""
    stack = [Node("")]
    pending = None
    for line_no, line in enumerate(text.lstrip("\ufeff").splitlines(), 1):
        for token in re.split(r"([{}])", line.partition("//")[0]):
            token = token.strip()
            if not token:
                continue
            if token == "{":
                if not pending:
                    raise ValueError(f"missing node name on line {line_no}")
                node = Node(pending)
                stack[-1].children.append(node)
                stack.append(node)
                pending = None
            elif token == "}":
                if len(stack) == 1:
                    raise ValueError(f"unexpected closing brace on line {line_no}")
                stack.pop()
                pending = None
            elif "=" in token:
                key, value = token.split("=", 1)
                stack[-1].values.append((key.strip(), value.strip()))
                pending = None
            else:
                pending = token
    if len(stack) != 1:
        raise ValueError(f"unclosed {stack[-1].name} node")
    return stack[0]
