# On the throwaway machine only: every HTTPS request of the browser's user goes through mitmproxy, which writes it down and passes it on.
sudo useradd -m mitm; sudo python3 -m venv /opt/mitm && sudo /opt/mitm/bin/pip -q install mitmproxy 2>&1 | tail -1
touch $REQLOG; chmod 666 $REQLOG; cp tools/mitm_log.py /tmp/mitm_log.py; chmod 644 /tmp/mitm_log.py; chmod o+x $HOME $PWD
sudo -u mitm env REQLOG=$REQLOG HOME=/home/mitm /opt/mitm/bin/mitmdump -q --mode transparent --listen-port 8080 -s /tmp/mitm_log.py > /tmp/mitm.txt 2>&1 &
for i in $(seq 40); do sudo test -f /home/mitm/.mitmproxy/mitmproxy-ca-cert.pem && break; sleep .5; done
sudo cp /home/mitm/.mitmproxy/mitmproxy-ca-cert.pem /usr/local/share/ca-certificates/mitm.crt; sudo update-ca-certificates | tail -1
sudo iptables -t nat -A OUTPUT -p tcp -m owner --uid-owner $(id -u) --dport 443 -j REDIRECT --to-ports 8080
sudo iptables -A OUTPUT -p udp -m owner --uid-owner $(id -u) --dport 443 -j REJECT
sudo ip6tables -A OUTPUT -p tcp -m owner --uid-owner $(id -u) --dport 443 -j REJECT
curl -s -m 10 -o /dev/null -w "proxy check %{http_code}\n" "https://www.google.com/complete/search?client=chrome&q=proxycheck"; tail -2 $REQLOG | cut -c1-200; cat /tmp/mitm.txt | head; : > $REQLOG
