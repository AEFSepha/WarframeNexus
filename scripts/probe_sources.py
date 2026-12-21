"""Read-only stage-0 connectivity/schema probe; never treats failure as empty data."""
import datetime
import json
from pathlib import Path
import urllib.error
import urllib.request

SOURCES = {
    "glass_dock_readme": "https://raw.githubusercontent.com/Nixouuu/glass-dock/main/README.en.md",
    "glass_dock_license": "https://raw.githubusercontent.com/Nixouuu/glass-dock/main/LICENSE",
    "wfcd_license": "https://raw.githubusercontent.com/WFCD/warframe-items/master/LICENSE",
    "wfcd_warframes": "https://raw.githubusercontent.com/WFCD/warframe-items/master/data/json/Warframes.json",
    "worldstate": "https://api.warframestat.us/pc",
    "market_catalog": "https://api.warframe.market/v2/items",
    "market_docs": "https://docs.warframe.market/",
    "wiki_api": "https://wiki.warframe.com/api.php?action=query&meta=siteinfo&format=json",
    "official_drops": "https://www.warframe.com/droptables",
}


def probe(name, url):
    result = {"name": name, "url": url, "checked_at": datetime.datetime.now(datetime.timezone.utc).isoformat()}
    request = urllib.request.Request(url, headers={"User-Agent": "WarframeNexus-Research/0.1", "Accept": "application/json,text/html,text/plain"})
    try:
        with urllib.request.urlopen(request, timeout=25) as response:
            body = response.read(12 * 1024 * 1024 + 1)
            if len(body) > 12 * 1024 * 1024:
                raise ValueError("Response exceeds research size limit")
            result.update(status=response.status, final_url=response.url, bytes=len(body), content_type=response.headers.get("Content-Type"))
            if "json" in (result["content_type"] or "") or url.endswith(".json") or name == "wiki_api":
                data = json.loads(body)
                result["shape"] = type(data).__name__
                if isinstance(data, dict):
                    result["keys"] = list(data)[:30]
                    if name == "worldstate" and "timestamp" not in data:
                        raise ValueError("Worldstate missing timestamp")
                    if name == "market_catalog" and not isinstance(data.get("data"), list):
                        raise ValueError("Market catalog missing data array")
                    if name == "wiki_api" and not isinstance(data.get("query", {}).get("general"), dict):
                        raise ValueError("Wiki missing siteinfo query result")
                elif isinstance(data, list):
                    result["count"] = len(data)
                    result["first_item_keys"] = list(data[0]) if data else []
                else:
                    raise ValueError("Unexpected JSON root")
            result["ok"] = True
    except urllib.error.HTTPError as error:
        result.update(ok=False, status=error.code, error=str(error), retry_after=error.headers.get("Retry-After"))
    except Exception as error:
        result.update(ok=False, error=str(error))
    print(f"{name}: {result.get('status', 'network/schema error')} / {'OK' if result['ok'] else result['error']}", flush=True)
    return result


if __name__ == "__main__":
    results = [probe(name, url) for name, url in SOURCES.items()]
    destination = Path(__file__).resolve().parents[1] / "docs" / "source-probe.json"
    destination.write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(destination)
