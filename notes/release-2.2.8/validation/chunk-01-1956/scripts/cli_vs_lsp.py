import json,os,collections,sys
HERE=os.path.dirname(os.path.abspath(__file__)); RAW=os.path.join(HERE,'..','raw')
def lsp(b):
    d={}
    for l in open(f'{RAW}/p2-lsp-{b}.jsonl'):
        r=json.loads(l); d[r['file'].split('/')[-2]]={(x[0]+1,x[1]+1,x[2]) for x in r['diag']}
    return d
def cli(b):
    d={}
    for x in json.load(open(f'{RAW}/p2-cli-dir-{b}.json')):
        n=x['file'].split('/')[-2]; d[n]={(y['line'],y['column'],y['code']) for y in x['diagnostics']}
    return d
out={}
for b in ('base','fixed'):
    L,C=lsp(b),cli(b); same=0; diff=[]
    for n in sorted(L):
        if L[n]==C.get(n,set()): same+=1
        else: diff.append((n,sorted(L[n]-C.get(n,set())),sorted(C.get(n,set())-L[n])))
    print(b,'agree',same,'of',len(L),'differ',len(diff))
    codes=collections.Counter()
    for n,a,c in diff:
        for x in a: codes[('lsp-only',x[2])]+=1
        for x in c: codes[('cli-only',x[2])]+=1
    print('  ',dict(codes))
    out[b]=diff
json.dump(out,open(f'{RAW}/p2-cli-vs-lsp.json','w'))
