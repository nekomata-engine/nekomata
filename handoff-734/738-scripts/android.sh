source /tmp/env.sh; export PATH=/tmp/738bin:$PATH; cd /home/user/wt/738
scripts/build_android.sh; echo EXIT $?
cp /tmp/w/Cargo.lock.orig Cargo.lock
