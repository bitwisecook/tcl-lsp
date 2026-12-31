"""summary.py OUT.jsonl...: per issue, the edits offered and those that change the program."""
import sys,json,collections,re
ACT={3702:'Wrap code block',3703:'Rewrite to .eval',3704:'ASCII',3705:'noqa',3706:'data-group',3707:'Convert to switch',3708:'Inline variable',3709:'Extract selection|Inline proc',3710:'De Morgan',3711:'catch result',3712:'Extract into variable',3713:'Inline proc',3714:'[Bb]race expr|Wrap expression',3715:'option terminator',3735:'Inline variable|Extract selection'}
for f in sys.argv[1:]:
    c=collections.defaultdict(collections.Counter); bad=collections.defaultdict(list); n=collections.defaultdict(set)
    for l in open(f):
        r=json.loads(l); m=re.match(r'i(\d+)_',r['name'])
        if not m: print(r); continue
        i=int(m[1]); n[i].add(r['name']); own=re.search(ACT[i],r.get('title',''))
        c[i][('own ' if own else 'other ')+r['kind']]+=1
        if r['kind'] in('CHANGED','BADEDIT','EXC'): bad[i].append((bool(own),r['name'],r.get('title','')[:60],r.get('how'),(r.get('bad') or [None])[0],r.get('after')))
    print('==',f)
    for i in sorted(c): print(i,dict(c[i]))
    for i in sorted(bad):
        for own,*b in bad[i]:
            print('--',i,'OWN' if own else 'other',b[0],b[1],b[2],b[3]); print('   '+(b[4] or '').replace('\n','\n   ')[:600])
