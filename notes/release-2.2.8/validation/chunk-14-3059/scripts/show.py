import json,sys
def uris(x): return [y.get("uri") for y in (x if isinstance(x,list) else [x] if x else [])]
def show(p):
    a=json.load(open(p)); b=a["bundle"]
    print("##",p.split("raw/")[1], "| req", b["request"]["file"], b["request"].get("position"))
    for e in b["loadTree"]["edges"]:
        print("  edge",e["cause"],"written=",e.get("written"),"target=",e.get("target"),e.get("targetBase"),"idx=",e.get("tclIndex"),e["outcome"],e.get("reason"),"pkg=",(e.get("package") or {}).get("declaredBy"))
    print("  nodes:",[ (f["kind"],f["path"]) for f in b["loadTree"]["nodes"]])
    o=b["outputs"]
    print("  def",uris(o.get("definition")),"\n  refs",uris(o.get("references")))
    print("  diag",[ (d.get("code"),d.get("message")[:70], json.dumps(d.get("relatedInformation"))[:200]) for d in o["diagnostics"]])
for p in sys.argv[1:]: show(p)
