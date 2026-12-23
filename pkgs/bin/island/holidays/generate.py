"""Writes the holidays of every country as island reads them: an index, and a file per country."""

import json
import re
import sys
import warnings
from collections import defaultdict
from pathlib import Path

import holidays

ENGLISH = "en_US"
# Days that are not holidays, such as a Saturday worked in place of one.
WORKED = {"workday"}
FIRST = ("public", "de_facto")


def written(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, separators=(",", ":")), "utf-8")


def iso(folder, part):
    return json.loads((folder / f"iso_{part}.json").read_text("utf-8"))[part]


def turned(name):
    stem, _, rest = name.partition(", ")
    return f"{rest} {stem}" if rest and " and " not in rest else name


def country_names(folder):
    return {
        entry["alpha_2"]: entry.get("common_name") or turned(entry["name"])
        for entry in iso(folder, "3166-1")
    }


def class_name(country):
    return re.sub(r"(?<=[a-z])(?=[A-Z])", " ", country.__mro__[1].__name__)


def region_names(country, folder_names):
    aliases = {}
    for alias, code in getattr(country, "subdivisions_aliases", {}).items():
        aliases.setdefault(code, alias)
    return {
        code: folder_names.get(f"{country.country}-{code}") or aliases.get(code) or code
        for code in country.subdivisions
    }


def days(code, country, categories, years):
    languages = [country.default_language, ENGLISH]
    if ENGLISH not in country.supported_languages:
        languages[1] = country.default_language
    places = ["", *country.subdivisions]
    found = defaultdict(set)
    known = {}
    several = []
    for category in categories:
        for place in places:
            native, english = (
                holidays.country_holidays(
                    code,
                    subdiv=place or None,
                    years=years,
                    language=language,
                    categories=(category,),
                )
                for language in languages
            )
            for day in native:
                own, other = native.get_list(day), english.get_list(day)
                if len(own) == 1 and len(other) == 1:
                    known[own[0]] = other[0]
                    found[(day.isoformat(), category, own[0], other[0])].add(place)
                else:
                    several.append((day.isoformat(), category, place, own))
    for day, category, place, own in several:
        for name in own:
            found[(day, category, name, known.get(name, name))].add(place)
    rows = []
    for (day, category, own, other), where in sorted(found.items()):
        row = {"on": day, "category": category, "name": own}
        if other != own:
            row["english"] = other
        if len(where) < len(places):
            row["places"] = sorted(where)
        rows.append(row)
    return rows


def main():
    folder, out = Path(sys.argv[1]), Path(sys.argv[2])
    first, last = int(sys.argv[3]), int(sys.argv[4])
    warnings.simplefilter("ignore")
    out.mkdir(parents=True)
    names = country_names(folder)
    subdivisions = {entry["code"]: entry["name"] for entry in iso(folder, "3166-2")}
    index = []
    for code in holidays.list_supported_countries(include_aliases=False):
        country = getattr(holidays, code)
        categories = sorted(
            set(country.supported_categories) - WORKED,
            key=lambda each: (FIRST.index(each) if each in FIRST else len(FIRST), each),
        )
        rows = days(code, country, categories, range(first, last + 1))
        written(out / f"{code}.json", rows)
        regions = region_names(country, subdivisions)
        index.append(
            {
                "code": code,
                "name": names.get(code) or class_name(country),
                "categories": categories,
                "regions": sorted(regions.items(), key=lambda each: each[1]),
            }
        )
    index.sort(key=lambda each: each["name"])
    written(out / "index.json", index)


main()
