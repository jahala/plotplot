"""Writing findings down: text for a person, SARIF 2.1.0 for a machine."""
import json

from .findings import DIMENSIONS, RULES, dimension

_NOTES = {"typography": " (families; heading and body roles stay with the agent)",
          "access": " (what the source shows; rendered checks stay with a browser)"}


def judged_by(by):
    """The line that says which brand and which product layer judged."""
    brand = " ".join(filter(None, (by["brand"], by["version"])))
    product = "product %s (%s)" % (by["product"], by["productFrom"]) if by["product"] else "no product layer%s" % (
        " (%s)" % by["productFrom"] if by["productFrom"] else "")
    return "judged by %s in %s, %s" % (brand, by["folder"], product)


def text(findings, stage, has_contracts):
    """The report on one file."""
    out = []
    for f in findings:
        place = "line %d: " % f.line if f.line else ""
        out.append("%s [%s] %s%s%s" % (f.level.upper(), dimension(f), place, f.message, " Allowed: %s." % f.reason.rstrip(".") if f.reason else ""))
    out += ["", "--- petals check (deterministic) ---"]
    count = {(d, level): sum(1 for f in findings if dimension(f) == d and f.level == level)
             for d in DIMENSIONS for level in ("error", "warning", "note")}
    for d in DIMENSIONS:
        if d == "reuse" and not has_contracts:
            out.append("Reuse:    no contracts (.brand/components/ holds none)")
            continue
        label = "Colors:" if d == "color" else d.capitalize() + ":"
        notes = ", %d note(s) (%s stage)" % (count[d, "note"], stage) if d == "content" else _NOTES.get(d, "")
        out.append("%-9s %d error(s), %d warning(s)%s" % (label, count[d, "error"], count[d, "warning"], notes))
    errors, warnings = (sum(1 for f in findings if f.level == level) for level in ("error", "warning"))
    if errors:
        out.append("Result: FAIL (%d error(s) to fix, %d warning(s) to review)." % (errors, warnings))
    else:
        out.append("Result: PASS (%d warning(s) to review)" % warnings)
    return "\n".join(out) + "\n"


def sarif(judged, by, version):
    """One SARIF log for [(path, findings)]."""
    results = []
    for path, findings in judged:
        for f in findings:
            place = {"artifactLocation": {"uri": path}}
            if f.line:
                place["region"] = {"startLine": f.line}
            result = {"ruleId": f.rule, "level": f.level, "message": {"text": f.message}, "locations": [{"physicalLocation": place}]}
            if f.suggestion:
                result["properties"] = {"suggestion": f.suggestion}
            if f.reason:
                result["suppressions"] = [{"kind": "inSource" if f.reason_in_source else "external", "justification": f.reason}]
            results.append(result)
    driver = {"name": "petals", "version": version, "informationUri": "https://github.com/jahala/petals",
              "rules": [{"id": r.id, "shortDescription": {"text": r.description}} for _, r in sorted(RULES.items())]}
    return json.dumps({"$schema": "https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json", "version": "2.1.0",
                       "runs": [{"tool": {"driver": driver}, "properties": by, "results": results}]}, separators=(",", ":"), ensure_ascii=False) + "\n"


def rules(version):
    """The published list of rule ids, for a consumer to pin."""
    return json.dumps({"version": version, "rules": [r._asdict() for _, r in sorted(RULES.items())]}, indent=2) + "\n"
