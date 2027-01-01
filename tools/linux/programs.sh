# What the workflows call and Ubuntu lacks: lockf, a sh that is bash as on a Mac, and the fzf that ph was built with.
set -eu
sudo tee /usr/local/bin/lockf > /dev/null <<'LOCKF'
#!/bin/sh
# lockf -k [-s] [-t SECONDS] FILE COMMAND, by flock: 75 if another one has it.
wait=
while :; do case $1 in -k | -s) shift ;; -t) wait="-w $2"; shift 2 ;; *) break ;; esac; done
[ "$wait" = "-w 0" ] && wait=-n
exec flock -E 75 $wait "$@"
LOCKF
sudo chmod +x /usr/local/bin/lockf
sudo apt-get install -y -qq zsh tmux jq uuid-runtime libarchive-zip-perl > /dev/null
sudo ln -sf bash /bin/sh
curl -fsSLo /tmp/fzf.tgz https://github.com/junegunn/fzf/releases/download/v0.57.0/fzf-0.57.0-linux_amd64.tar.gz
echo "a3c087a5f40e8bb4d9bfb26faffa094643df111a469646bef53154a54af9ff92  /tmp/fzf.tgz" | sha256sum -c -
sudo tar xzf /tmp/fzf.tgz -C /usr/local/bin fzf
# On these machines others may write into zsh's folders, and then each new zsh asks whether that is fine.
zsh -fc 'autoload -U compaudit; compaudit' 2> /dev/null | sudo xargs -r chmod go-w || true
[ -z "$(zsh -fc 'autoload -U compaudit; compaudit' 2> /dev/null)" ]
