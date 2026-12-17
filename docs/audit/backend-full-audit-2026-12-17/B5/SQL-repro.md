# B5 统计与限额 SQL 复验（仅供隔离一次性空库）
从指定 Rhenium 根目录运行。统计仅需迁移 0001；在相同临时库追加 0004，再运行第二段。各段均有写模拟数据的操作，禁止连接生产或开发库；运行 psql 前必须指定一次性库。原测试进程已结束。

## test.py
```python
from pathlib import Path
import subprocess as sp,re,os
# 复用前先显式指定隔离实例；避免误用 psql 默认目标。
if not (os.environ.get('PGDATABASE')=='b5_test' and os.environ.get('PGHOST','').startswith('/tmp/b5-contest-check-') and os.environ.get('PGPORT')=='55483'):
    raise SystemExit('请只使用本次专用的临时 PG 实例')
cmd=['psql','-XAtq','-v','ON_ERROR_STOP=1']
def sql(s):return sp.check_output(cmd,input=s,text=True).strip()
text=Path('backend/crates/rhenium-contest/src/rank/service.rs').read_text().split('pub(super) async fn statistics(')[1]
q=re.findall(r'"(SELECT .*?)",',text,re.S);assert len(q)==2
print('isolation:',sql('show transaction_isolation;'))
print(sql("""INSERT INTO problem (id,title) VALUES (1,'A'); INSERT INTO contest (id,creator_id,title,start_time,end_time) VALUES (1,1,'Demo','2026-01-01 00:00Z','2026-01-01 02:00Z'); INSERT INTO contest_problem(contest_id,problem_id,display_seq) VALUES (1,1,0); INSERT INTO contest_user(contest_id,user_id) VALUES (1,2); INSERT INTO submission(problem_id,user_id,contest_id,language_id,status,code,client_ip,created_at) VALUES (1,2,1,1,5,'sample','127.0.0.1','2026-01-01 00:15Z');"""))
for a in (False,True):
 sql('UPDATE submission SET status=5;')
 p=sp.Popen(cmd,text=True,stdin=sp.PIPE,stdout=sp.PIPE,bufsize=1)
 def query(s):
  p.stdin.write(s+'\n');p.stdin.flush();return p.stdout.readline().strip()
 start='BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;' if a else ''
 args="(1,'2026-01-01 00:00Z','2026-01-01 02:00Z')"
 print('repeatable:',a)
 one=query(start+' PREPARE problem_stats(bigint,timestamptz,timestamptz) AS '+q[0]+'; EXECUTE problem_stats'+args+';')
 print('per problem:',one)
 sql('UPDATE submission SET status=0;')
 two=query('PREPARE overall(bigint,timestamptz,timestamptz) AS '+q[1]+'; EXECUTE overall'+args+';')
 print('total:',two)
 assert one.split('|')[4]=='0' and two.split('|')[-1]==('0' if a else '1')
 p.stdin.close();assert p.wait()==0
```

## lineup.py
```python
from pathlib import Path
import subprocess as sp,re,os
# 复用前先显式指定隔离实例；避免误用 psql 默认目标。
if not (os.environ.get('PGDATABASE')=='b5_test' and os.environ.get('PGHOST','').startswith('/tmp/b5-contest-check-') and os.environ.get('PGPORT')=='55483'):
    raise SystemExit('请只使用本次专用的临时 PG 实例')
cmd=['psql','-XAtq','-v','ON_ERROR_STOP=1']
def sql(s):return sp.check_output(cmd,input=s,text=True).strip()
text=Path('backend/crates/rhenium-contest/src/problem/service.rs').read_text()
lineup,detail,langs=re.findall(r'"(SELECT .*?)",',text,re.S)
task=re.search(r'"(SELECT input.ordinality.*?)",',Path('backend/crates/rhenium-submission/src/submit/task.rs').read_text(),re.S)[1]
print(sql('''BEGIN;
INSERT INTO language(id,name,is_enabled) VALUES (1,'X',true),(2,'Y',true),(3,'Z',false);
INSERT INTO problem_language (problem_id,language_id) VALUES(1,1),(1,2),(1,3);
INSERT INTO contest (id,creator_id,title,start_time,end_time) VALUES (2,1,'Demo2','2026-01-01 00:00Z','2026-01-01 02:00Z');
INSERT INTO contest_problem (contest_id,problem_id,display_seq,memory_limit_mb) VALUES(2,1,0,256);
UPDATE contest_problem SET time_limit_ms=1200 WHERE contest_id=1;
INSERT INTO contest_language (contest_id,language_id) VALUES(1,1),(1,3),(2,2);
COMMIT;'''))
for c in (1,2):
 row=sql('PREPARE a(bigint,timestamptz,timestamptz,bigint) AS '+lineup+f"; EXECUTE a({c},'2026-01-01 00:00Z','2026-01-01 02:00Z',2);")
 d=sql('PREPARE b(bigint,int) AS '+detail+f'; EXECUTE b({c},0);')
 l=sql('PREPARE b(bigint,bigint) AS '+langs+f'; EXECUTE b({c},1);')
 print('contest',c,'list',row,'detail limits',d.split('|')[-3:],'languages',l)
 assert row.split('|')[3:6]==d.split('|')[-3:] and l.split('|')[0]==str(c)
rows=sql('PREPARE a(bigint[],bigint[],bigint[]) AS '+task+"; EXECUTE a('{1,1,1}','{1,2,NULL}','{1,2,1}');")
lim=[line.split('|')[5:8] for line in sorted(rows.splitlines())];print('metadata limits:',lim);assert lim==[['1200','512','128'],['1000','256','128'],['1000','512','128']]
```
