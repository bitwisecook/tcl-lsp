import pickle,sys,difflib
cs,res=pickle.load(open('corp.pkl','rb'));r={(n,i):(o,t,d) for n,i,o,t,d in res}
import collections
c=collections.Counter();rs='rs' in sys.argv
for i,(k,t) in enumerate(cs):
    if ('B',i) not in r: continue
    b=r['B',i];a=r['A',i]
    if a==b: continue
    c[k[0].endswith('.rs')]+=1
    if k[0].endswith('.rs')!=rs: continue
    da=collections.Counter(a[2]);db=collections.Counter(b[2])
    print('==',i,k[0],'opt',b[0],'->',a[0],'diag -',list((db-da).elements()),'+',list((da-db).elements()))
    print('  ','\n   '.join(x for x in difflib.unified_diff((b[1] or '').split('\n'),(a[1] or '').split('\n'),lineterm='',n=0) if not x.startswith(('---','+++'))))
print(len(cs),c)
