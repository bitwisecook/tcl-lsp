import sys
sys.path.insert(0,'/mnt/project-files/release-2.2.8/wname')
import renlib as L
L.NEW[0]=lambda f,w:[('free','zfresh')]
D='namespace eval app {\n  proc inc {} {return i}\n}\n'
for n,b in {'two':'proc tmp {ns f} {${ns}::$f}\nputs [tmp app inc]\n','twice':'proc tmp {ns f} {${ns}::$f}\nputs [tmp app inc]\nproc tmp {} {return 1}\nputs [tmp]\n','twicebefore':'proc tmp {} {return 1}\nputs [tmp]\nproc tmp {ns f} {${ns}::$f}\nputs [tmp app inc]\n','catch':'puts [catch {proc tmp {ns f} {${ns}::$f}; tmp app inc} r]:$r\n','catch2':'puts [catch {proc tmp {ns f} {${ns}::$f}; tmp app inc} r]:$r\nputs [catch {proc tmp {} {return 1}; tmp} r]:$r\n','full':'proc tmp {ns f} {::${ns}::$f}\nputs [tmp app inc]\n','one':'proc tmp {f} {app::$f}\nputs [tmp inc]\n'}.items(): L.add(n,D+b,'inc')
L.main()
