"""Extract previously inspected reporter Tcl snippets. Replay uses saved files."""
from pathlib import Path
import subprocess, re, json, hashlib
root=Path(__file__).resolve().parent/'reporters'
sources={}
for n in [2265,2497,2501,2502,2503,2505,2574,2728,2166,2573]:
    endpoint={2166:'comments/5765255006',2573:'comments/7460555519'}.get(n,str(n))
    src='repos/bitwisecook/tcl-lsp/issues/'+endpoint
    body=json.loads(subprocess.check_output(['gh','api',src]))['body'].replace('\r\n','\n')
    blocks=re.findall(r'(?ms)^`{3,4}(?:tcl)?[ \t]*\n(.*?)^`{3,4}',body)
    assert len(blocks)==(2 if n==2505 else 1),n
    for index,block in enumerate(blocks):
        file=root/str(n)/('exact.tcl' if index==0 else 'example-2.tcl')
        file.parent.mkdir(parents=True,exist_ok=True)
        file.write_text(block)
        sources[str(file.relative_to(root))]=dict(api=src,block=index+1,sha256=hashlib.sha256(file.read_bytes()).hexdigest())
(root/'sources.json').write_text(json.dumps(sources,indent=2)+'\n')
