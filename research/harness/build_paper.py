"""PAPER.src.md + results/*.md + knowledge-graph.json -> PAPER.md"""
import json, os, re
R = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")


def kg():
    g = json.load(open(os.path.join(R, "knowledge-graph.json")))
    nodes = {n["id"]: n for n in g["nodes"]}
    shape = {"stage": ("[", "]"), "technique": ("(", ")"), "knob": ("[/", "/]"), "experiment": ("{{", "}}"), "finding": (">", "]"), "decoder": ("[(", ")]")}
    out = ["```mermaid", "graph LR"]
    for n in g["nodes"]:
        a, b = shape[n["type"]]
        out.append(f'  {n["id"]}{a}"{n["label"].replace(chr(34), "")}"{b}')
    for f, rel, t in g["edges"]:
        out.append(f"  {f} -->|{rel}| {t}")
    out.append("```")
    # compact tables (readable without a mermaid renderer)
    out += ["", "| technique | exploits stage | knobs | measured in | finding |", "|---|---|---|---|---|"]
    for n in g["nodes"]:
        if n["type"] != "technique":
            continue
        i = n["id"]
        st = [nodes[t]["label"] for f, r, t in g["edges"] if f == i and r == "exploits"]
        kn = [nodes[f]["label"] for f, r, t in g["edges"] if t == i and r == "controls"]
        ex = [f for f, r, t in g["edges"] if t == i and r == "measures"]
        fi = [nodes[t]["label"] for e in ex for f, r, t in g["edges"] if f == e and r == "found"]
        out.append(f"| {n['label']} | {', '.join(st) or '-'} | `{'`, `'.join(kn)}` | {', '.join(ex) or '-'} | {'; '.join(fi) or '-'} |" if kn else f"| {n['label']} | {', '.join(st) or '-'} | - | {', '.join(ex) or '-'} | {'; '.join(fi) or '-'} |")
    return "\n".join(out)


src = open(os.path.join(R, "PAPER.src.md")).read()


def sub(m):
    k = m.group(1)
    if k == "knowledge_graph":
        return kg()
    p = os.path.join(R, "results", k + ".md")
    if not os.path.exists(p):
        return f"*(results pending: run `experiments.py {k.split('_')[0]}`)*"
    t = open(p).read().strip().split("\n")
    return "\n".join(t[1:]).strip()  # drop the ### title (the paper has its own heading)


open(os.path.join(R, "PAPER.md"), "w").write(re.sub(r"\{\{(\w+)\}\}", sub, src))
print("PAPER.md written")
