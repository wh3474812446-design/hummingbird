"""macOS-only offline client discovery against the locally packaged, unapproved app."""
import json
import os
from pathlib import Path
import queue
import shutil
import signal
import subprocess
import tempfile
import threading
import time

BIN = Path(__file__).resolve().parents[1] / 'target/debug/bundle/macos/Hummingbird.app/Contents/MacOS'
DSH = Path('/Applications/DeepSeek Harness.app/Contents/MacOS/DeepSeek Harness')
TOOLS = set("recall record_scene remember manage_stage update_model search_timeline forget tidy import read_rules".split())


def start(home, args, **extra):
    # One test process group per application. No credentials, persistent profiles or IP connections.
    env = dict(HOME=str(home), CODEX_HOME=str(home/'codex'), DSH_HOME=str(home/'dsh'),
               TMPDIR=str(home), HUMMINGBIRD_HOME=str(home), PATH=os.environ['PATH'], **extra)
    profile = f'''(version 1)(allow default)(deny network*)(allow network* (local unix-socket) (remote unix-socket))
    (deny file-write*)(allow file-write* (subpath "{home}") (literal "/dev/null") (literal "/dev/tty"))'''
    return subprocess.Popen(['/usr/bin/sandbox-exec','-p',profile,*args],cwd=home,env=env,
        start_new_session=True,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)


def stop(proc):
    if proc.poll() is None:
        os.killpg(proc.pid,signal.SIGTERM)
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            os.killpg(proc.pid,signal.SIGKILL)
            proc.wait(timeout=3)


def codex(home):
    binary=shutil.which('codex')
    if not binary:
        raise RuntimeError('codex CLI 未安装')
    (home/'codex').mkdir()
    p=start(home,[binary,'app-server','--stdio','-c',f'mcp_servers.hummingbird.command="{BIN}/hummingbird-bridge"',
                  '-c',f'mcp_servers.hummingbird.env.HUMMINGBIRD_HOME="{home}"','-c','analytics.enabled=false'])
    inbox=queue.Queue()
    def incoming():
        for line in p.stdout:
            inbox.put(json.loads(line))
        inbox.put(None)
    threading.Thread(target=incoming,daemon=True).start()
    def call(method,params,serial=None):
        request=dict(jsonrpc='2.0',method=method,params=params)
        if serial is not None:
            request['id']=serial
        p.stdin.write(json.dumps(request)+'\n')
        p.stdin.flush()
        deadline=time.monotonic()+20
        while serial is not None:
            msg=inbox.get(timeout=max(0,deadline-time.monotonic()))
            if msg is None:
                raise RuntimeError('app-server 已关闭')
            if msg.get('id')==serial:
                if 'error' in msg:
                    raise RuntimeError(msg['error'])
                return msg['result']
    try:
        call('initialize',{'clientInfo':{'name':'hb-check','version':'1.0.0'},'capabilities':{'experimentalApi':True}},1)
        call('initialized',{})
        listing=call('mcpServerStatus/list',{'serverName':'hummingbird','detail':'toolsAndAuthOnly'},2)
        service=next(x for x in listing['data'] if x['name']=='hummingbird')
        return set(service['tools'])
    finally:
        stop(p)


def deepseek(home):
    # Use the shipped client's own validate/probe methods. This does not start a chat.
    script="""
    const root='/Applications/DeepSeek Harness.app/Contents/Resources/app.asar/dsh/node_modules/@deepseek-ai/'
    const {Context}=require(root+'cordis')
    const {McpClientHost}=require(root+'dsh-mcp-client')
    const host=new McpClientHost(new Context())
    const config=host.validate({serverName:'hummingbird',transport:'stdio',command:process.argv[1],
      env:{HUMMINGBIRD_HOME:process.env.HUMMINGBIRD_HOME}},['hummingbird'])
    host.probe(config,{timeoutMs:10000}).then(result=>{
      if(!result.ok||result.truncated)throw new Error(JSON.stringify(result))
      console.log(JSON.stringify(result.toolNames))
    }).catch(e=>{console.error(e);process.exitCode=1})
    """
    p=start(home,[DSH,'-e',script,str(BIN/'hummingbird-bridge')],ELECTRON_RUN_AS_NODE='1')
    try:
        output,_=p.communicate(timeout=20)
        if p.returncode:
            raise RuntimeError(f'探测进程返回 {p.returncode}')
        return set(json.loads(output.strip().splitlines()[-1]))
    finally:
        stop(p)


if __name__=='__main__':
    failed=0
    for client in [codex,deepseek]:
        try:
            with tempfile.TemporaryDirectory(dir='/tmp',prefix='hb-probe-') as tmp:
                home=Path(tmp).resolve()
                app=start(home,[BIN/'hummingbird','--background','-ApplePersistenceIgnoreState','YES'])
                try:
                    for _ in range(120):
                        if (home/'mcp.sock').is_socket() or app.poll() is not None:
                            break
                        time.sleep(.1)
                    if not (home/'mcp.sock').is_socket():
                        raise RuntimeError('隔离 App 未启动')
                    names=client(home)
                    if names!=TOOLS or app.poll() is not None:
                        raise RuntimeError(f'缺少 {TOOLS-names}，多出 {names-TOOLS}，App 退出码 {app.poll()}')
                    print(client.__name__, 'PASS',len(names),'tools')
                finally:
                    stop(app)
        except Exception as exc:
            failed+=1
            print(client.__name__, 'FAILED',repr(exc))
    raise SystemExit(failed)
