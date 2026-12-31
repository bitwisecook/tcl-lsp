# range formatting after a closing brace: no crash, no invented text
import sys,os,time,tempfile
sys.path.insert(0,'/tmp/steward-sets/run/wlsp');import lsp
for b in sys.argv[1:]:
    d=tempfile.mkdtemp(prefix='steward-rf-');s=lsp.S(b,d);r=[]
    for i,x in enumerate(['','x','é','$x','{c}','»😀',' ;# é']):
        t='proc p {} {\nputs   1\n}'+x+'\n';f=f'a{i}.tcl';s.open(f,t);s.settle(f,10)
        for l in range(4):
            e=s.rq('textDocument/rangeFormatting',{'textDocument':{'uri':s.u(f)},'range':{'start':{'line':l,'character':0},'end':{'line':l,'character':1}},'options':{'tabSize':4,'insertSpaces':True}},15)
            if s.dead or isinstance(e,dict):r.append((x,l,'DEAD' if s.dead else e))
            elif e and x and any(y['newText'].strip() not in t for y in e):r.append((x,l,e[0]['newText']))
    print(b,'bad',len(r),r[:4]);s.close()
