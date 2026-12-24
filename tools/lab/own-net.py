"""Runs a program in its own network, so its connection can be cut without touching the computer's.
Usage: own-net.py CONTROL COMMAND...     then: echo cut > CONTROL (packets vanish), echo off > CONTROL (cable out), echo on > CONTROL
Outgoing TCP and DNS are caught inside the private network and carried on by a helper outside. Needs nft; no root."""
import array, os, socket, struct, subprocess, sys, threading, time
def pipe(x, y):
    try:
        while d := x.recv(65536): y.sendall(d)
    except OSError: pass
    for s, how in ((y, socket.SHUT_WR), (x, socket.SHUT_RD)):
        try: s.shutdown(how)
        except OSError: pass
def outside(ch):
    """Real connections: gets a socket and the address it wanted, over the socket pair."""
    dns = next((l.split()[1] for l in open('/etc/resolv.conf') if l.startswith('nameserver')), '1.1.1.1')
    def tcp(fd, host, port):
        s = socket.socket(fileno=fd)
        try: r = socket.create_connection((host, port), 20)
        except OSError: s.close(); return
        r.settimeout(None); threading.Thread(target=pipe, args=(s, r), daemon=True).start(); pipe(r, s)
    def udp(fd, q):
        s = socket.socket(fileno=fd); r = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); r.settimeout(6)
        try: r.sendto(q, (dns, 53)); s.send(r.recv(4096))
        except OSError: pass
        s.close()
    while True:
        m, anc, *_ = ch.recvmsg(4200, socket.CMSG_LEN(4))
        if not m: return
        fd = array.array('i', anc[0][2])[0]
        if m[:1] == b'T': threading.Thread(target=tcp, args=(fd, socket.inet_ntoa(m[1:5]), struct.unpack('!H', m[5:7])[0]), daemon=True).start()
        else: threading.Thread(target=udp, args=(fd, m[1:]), daemon=True).start()
def ask(kind, fd): ch.sendmsg([kind], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', [fd]))])
def catch_tcp():
    l = socket.create_server(('127.0.0.1', 9999), backlog=256)
    while True:
        s, _ = l.accept(); d = s.getsockopt(socket.SOL_IP, 80, 16)          # SO_ORIGINAL_DST: where it wanted to go
        ask(b'T' + d[4:8] + d[2:4], s.fileno()); s.close()
def catch_dns():
    u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); u.bind(('127.0.0.1', 9953))
    def one(q, who):
        x, y = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM); ask(b'U' + q, y.fileno()); y.close(); x.settimeout(7)
        try: u.sendto(x.recv(4096), who)
        except OSError: pass
        x.close()
    while True: threading.Thread(target=one, args=u.recvfrom(4096), daemon=True).start()
sh = lambda c: subprocess.run(['sh', '-c', c], check=True)
def control(path):
    """Follows the words written to the control file."""
    now = 'on'
    while True:
        time.sleep(.1)
        try: want = open(path).read().strip()
        except OSError: continue
        if want == now or want not in ('on', 'off', 'cut'): continue
        sh('nft flush chain ip t f' + ('' if want == 'on' else '; nft add rule ip t f tcp dport 9999 drop; nft add rule ip t f tcp sport 9999 drop; nft add rule ip t f udp dport 9953 drop'))
        sh('ip link set d0 down' if want == 'off' else 'ip link set d0 up; ip route replace default via 10.9.9.1'); now = want
        print('network', now, flush=True)
if sys.argv[1] == 'inside':
    ch = socket.socket(fileno=int(sys.argv[2])); ctl, cmd = sys.argv[3], sys.argv[4:]
    sh("""ip link set lo up; ip link add d0 type dummy; ip addr add 10.9.9.2/24 dev d0; ip link set d0 up; ip route add default via 10.9.9.1
        nft add table ip t; nft 'add chain ip t o { type nat hook output priority -100; }'; nft 'add chain ip t f { type filter hook input priority 0; }'
        nft add rule ip t o ip daddr != 127.0.0.0/8 tcp dport 1-65535 redirect to :9999; nft add rule ip t o udp dport 53 redirect to :9953
        d=$(mktemp -d); echo nameserver 10.9.9.1 > $d/r; grep -v ^hosts: /etc/nsswitch.conf > $d/n; echo hosts: files dns >> $d/n
        mount --bind $d/r /etc/resolv.conf; mount --bind $d/n /etc/nsswitch.conf; rm -rf -- "${d:?}" """)
    for f, *a in ((catch_tcp,), (catch_dns,), (control, ctl)): threading.Thread(target=f, args=a, daemon=True).start()
    sys.exit(subprocess.run(cmd).returncode)
a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
if os.fork() == 0: b.close(); outside(a); os._exit(0)
a.close(); open(sys.argv[1], 'w').write('on')
sys.exit(subprocess.run(['unshare', '--map-current-user', '--keep-caps', '-n', '-m', sys.executable, os.path.abspath(__file__), 'inside', str(b.fileno()), os.path.abspath(sys.argv[1]), *sys.argv[2:]], pass_fds=[b.fileno()]).returncode)
