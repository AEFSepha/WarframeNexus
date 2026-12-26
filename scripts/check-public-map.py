"""Release guard: public map may contain only the separately observed graph."""
from pathlib import Path
import json

root = Path(__file__).resolve().parents[1]
src = root / "apps/nexus-desktop/src"
if (src / "star_chart_topology.json").exists():
    raise SystemExit("Public release cannot include the locally licensed topology snapshot")

def read_observation(name, prefix):
    raw = (src / name).read_text(encoding="utf-8")
    lowered = raw.lower()
    for prohibited in ("wiki.warframe.com", "cc by-nc-sa", "source_sha256_utf8_normalized"):
        if prohibited in lowered:
            raise SystemExit(f"{name}: restricted-source marker found: {prohibited}")
    data = json.loads(raw)
    if not isinstance(data.get("provenance"), str) or not data["provenance"].startswith(prefix):
        raise SystemExit(f"{name}: missing direct-observation provenance")
    if set(data) != {"provenance", "regions"}:
        raise SystemExit(f"{name}: unexpected schema")
    return data["regions"]

positions = read_observation("star_chart_positions.json", "Manually measured from live Warframe navigation screens")
links = read_observation("star_chart_observed_links.json", "Manual transcription of line relationships observed directly")
if set(positions) != set(links):
    raise SystemExit("Position and link datasets must describe the same observed regions")
total_nodes = total_refs = total_landmarks = total_edges = 0

def ensure(condition, context):
    if not condition:
        raise SystemExit(context)

for region, graph in links.items():
    layout = positions[region]
    ensure(set(graph) == {"nodes", "reference_nodes", "edges"}, f"{region}: unexpected graph fields")
    ensure(set(layout) == {"center", "radius", "nodes", "refs", "landmarks"}, f"{region}: unexpected layout fields")
    ensure(all(layout["nodes"].get(i, {}).get("name") == name for i, name in graph["nodes"].items()),
           f"{region}: graph node must match its exact observed catalogue label")
    refs = graph["reference_nodes"]
    ensure(set(refs) == set(layout["refs"]), f"{region}: reference position mismatch")
    ensure(not (set(refs) & set(layout["landmarks"])), f"{region}: duplicate marker identity")
    for marker_id, marker in refs.items():
        ensure(marker_id.startswith(f"observed:{region}:") and set(marker) == {"name", "kind"},
               f"{region}: noncatalogue reference is not independently identified")
        ensure(layout["refs"][marker_id]["name"] == marker["name"], f"{region}: reference label mismatch")
    ensure(all(i.startswith(f"observed:{region}:") for i in layout["landmarks"]),
           f"{region}: unexpected landmark identity")
    endpoints = set(graph["nodes"]) | set(refs)
    seen = set()
    for edge in graph["edges"]:
        ensure(len(edge) == 2 and edge[0] != edge[1] and set(edge) <= endpoints,
               f"{region}: edge with unresolved/local-mismatched identity")
        pair = tuple(sorted(edge))
        ensure(pair not in seen, f"{region}: duplicate observed line")
        seen.add(pair)
    total_nodes += len(layout["nodes"])
    total_refs += len(refs)
    total_landmarks += len(layout["landmarks"])
    total_edges += len(seen)

ensure(total_nodes > 0 and total_edges > 0, "Empty observed maps")
print(f"Public map: {total_nodes} observed catalogue positions, {total_refs} local references, "
      f"{total_landmarks} informational markers, {total_edges} observed lines; restricted snapshot absent.")
