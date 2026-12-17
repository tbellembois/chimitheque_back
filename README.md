[![Rust](https://github.com/tbellembois/chimitheque_back/actions/workflows/rust.yml/badge.svg)](https://github.com/tbellembois/chimitheque_back/actions/workflows/rust.yml)

Full Rest API for the Chimitheque application.

sqlite extension: <https://github.com/asg017/sqlite-regex?tab=readme-ov-file>

For development purposes, you can run the following command:

```bash
SQLITE_EXTENSION_DIR="/PATH/TO/chimitheque_back/src/extensions" DB_PATH="/PATH/TO/chimitheque.sqlite" BYPASS_AUTH=true KEYCLOAK_BASE_URL="" KEYCLOAK_CLIENT_ID="" KEYCLOAK_REALM="" cargo run .
```

The server will run with the `admin@chimitheque.fr` connected user.
