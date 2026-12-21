#!/usr/bin/env bash
# 23 / 24 课的 PostgreSQL 演练环境：用 Docker 起一个一次性的 PG，导入 shop 库。
# 不需要 sudo、不碰本机的 PG 服务；练完 down 掉即可。
#
#   ./setup/pg-docker.sh up            启动容器 + 建 shop 库（schema + seed）
#   ./setup/pg-docker.sh reset         只重置 shop 数据（DCL/备份演练做坏了用）
#   ./setup/pg-docker.sh psql [role]   进入 shop 库（默认超级用户 postgres；角色需先 CREATE ROLE）
#   ./setup/pg-docker.sh down          删除容器（数据全部丢弃）
#
# 可用环境变量覆盖：PG_IMAGE（默认 postgres:15-alpine）PG_CONTAINER（learn-pg）
#                   PG_PORT（55432）PG_PASSWORD（learn）
set -euo pipefail

IMAGE=${PG_IMAGE:-postgres:15-alpine}
NAME=${PG_CONTAINER:-learn-pg}
PORT=${PG_PORT:-55432}
PASS=${PG_PASSWORD:-learn}
ROOT=$(cd "$(dirname "$0")/.." && pwd)

load_shop() {
    local try
    for try in 1 2 3; do
        # 镜像初始化时会先起一个临时服务器再重启，导入可能撞上重启，所以重试
        if docker exec "$NAME" psql -U postgres -qc "CREATE DATABASE shop" 2>/dev/null \
           && docker exec -i "$NAME" psql -U postgres -d shop -qv ON_ERROR_STOP=1 < "$ROOT/setup/schema.pg.sql" 2>/dev/null \
           && docker exec -i "$NAME" psql -U postgres -d shop -qv ON_ERROR_STOP=1 < "$ROOT/setup/seed.pg.sql" >/dev/null 2>&1; then
            docker exec "$NAME" psql -U postgres -d shop -tAc \
              "SELECT 'shop 就绪: products=' || (SELECT COUNT(*) FROM products) || ' orders=' || (SELECT COUNT(*) FROM orders) \
               || ' reviews=' || (SELECT COUNT(*) FROM reviews)"
            return 0
        fi
        sleep 2
    done
    echo "导入 shop 失败，查看日志: docker logs $NAME" >&2
    exit 1
}

case "${1:-help}" in
    up)
        if docker container inspect "$NAME" >/dev/null 2>&1; then
            echo "容器 $NAME 已存在，先执行 down 或用 reset 重置数据" >&2
            exit 1
        fi
        docker run -d --name "$NAME" -e POSTGRES_PASSWORD="$PASS" -p "$PORT:5432" "$IMAGE" >/dev/null
        for _ in $(seq 1 60); do
            docker exec "$NAME" psql -U postgres -tAc "SELECT 1" >/dev/null 2>&1 && break
            sleep 1
        done
        load_shop
        echo "进入: ./setup/pg-docker.sh psql        从宿主机连: psql -h localhost -p $PORT -U postgres -d shop（密码 $PASS）"
        ;;
    reset)
        docker exec "$NAME" psql -U postgres -qc "DROP DATABASE IF EXISTS shop WITH (FORCE)"
        load_shop
        ;;
    psql)
        docker exec -it "$NAME" psql -U "${2:-postgres}" -d shop
        ;;
    down)
        docker rm -f "$NAME" >/dev/null
        echo "已删除容器 $NAME"
        ;;
    *)
        sed -n '3,9p' "$0" | sed 's/^# \{0,1\}//'
        ;;
esac
