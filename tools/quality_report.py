#!/usr/bin/env python3
"""Reproducible structural and coverage report; manual linguistic review remains distinct."""
import json,sqlite3,sys,pathlib
sys.stdout.reconfigure(encoding='utf-8')
path=pathlib.Path(sys.argv[1] if len(sys.argv)>1 else '.local/dictionary.sqlite')
c=sqlite3.connect(f'file:{path}?mode=ro',uri=True)
words=['the','be','and','of','a','in','to','have','it','I','that','for','you','he','with','on','do','say','this','they','at','but','we','his','from','not','by','she','or','as','what','go','their','can','who','get','if','would','her','all','my','make','about','know','will','up','one','time','there','year','so','think','when','which','them','some','me','people','take','out','into','just','see','him','your','come','could','now','than','like','other','how','then','its','our','two','more','these','want','way','look','first','also','new','because','day','use','no','man','find','here','thing','give','many','well','only','those','tell','very','even']
missing=[w for w in words if not c.execute('select 1 from lexemes where normalized=?',(w.lower(),)).fetchone()]
report={'database':path.name,'integrity':c.execute('pragma quick_check').fetchone()[0],'headwords':c.execute('select count(*) from lexemes').fetchone()[0],'unique_senses':c.execute('select count(*) from senses').fetchone()[0],'sample_headwords':len(words),'sample_missing':missing,'manual_linguistic_review':'pending; structural validation does not establish translation quality','provenance':json.loads(c.execute("select value from metadata where key='source'").fetchone()[0])}
row=c.execute("select value from metadata where key='additional_sources'").fetchone()
report['additional_sources']=json.loads(row[0]) if row else []
print(json.dumps(report,ensure_ascii=False,indent=2))
