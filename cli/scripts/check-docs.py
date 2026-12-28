"""Check repository-local documentation links and self-contained SVGs in CI."""

import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
NOTICES = "THIRD_PARTY_NOTICES.md"
EXTERNAL_LINKS = ("https://", "mailto:")
LINK = re.compile(r'\]\(([^ )]+)\)|(?:src|href)="([^"]+)"')
SVG = "{http://www.w3.org/2000/svg}"
ACTIVE_ELEMENTS = {SVG + "script", SVG + "foreignObject"}


def missing_links(document):
    text = document.read_text(encoding="utf-8")
    relative_name = document.relative_to(ROOT)

    for markdown, html in LINK.findall(text):
        destination = (markdown or html).partition("#")[0]
        if not destination or destination.startswith(EXTERNAL_LINKS):
            continue

        target = (document.parent / destination).resolve()
        if not target.is_relative_to(ROOT.parent) or not target.exists():
            yield f"{relative_name}: invalid local link {destination}"


def check_svg(image):
    root = ET.parse(image).getroot()
    if root.tag != SVG + "svg" or root.find(SVG + "title") is None:
        yield f"{image.name}: missing SVG root or title"

    for element in root.iter():
        if element.tag in ACTIVE_ELEMENTS:
            yield f"{image.name}: active content"

        for name, value in element.attrib.items():
            if name.endswith("href") and not value.startswith("#"):
                yield f"{image.name}: external reference"


def main():
    documents = sorted(ROOT.glob("*.md")) + sorted(DOCS.rglob("*.md"))
    images = sorted((DOCS / "assets").glob("*.svg"))

    problems = []
    for document in documents:
        # Bundled third-party license text can contain upstream relative links.
        if document.name == NOTICES:
            continue
        problems.extend(missing_links(document))

    for image in images:
        problems.extend(check_svg(image))

    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1

    print(f"Checked {len(documents)} documents and {len(images)} illustrations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
