#!/bin/sh
# 用法：console/demo/publish.sh <dist-demo 目录>
# 把编译好的演示站整体替换到 gh-pages 分支。该分支只留最新一次提交，避免仓库越来越大。
set -eu
dist=$(cd "${1:?请给出 dist-demo 目录}" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)
for f in index.html 404.html console/index.html workspace/index.html .nojekyll; do
  [ -f "$dist/$f" ] || { echo "演示站不完整，缺少 $f" >&2; exit 1; }
done
origin=$(git -C "$root" remote get-url origin)
source=$(git -C "$root" rev-parse --short HEAD)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp -R "$dist/." "$work/"
cd "$work"
git init -q -b gh-pages
git config user.name "$(git -C "$root" log -1 --format=%an)"
git config user.email "$(git -C "$root" log -1 --format=%ae)"
git add -A
git commit -q -m "演示站 · 对应源码 $source"
git push -q --force "$origin" gh-pages
echo "已推送 gh-pages，对应源码 $source"
