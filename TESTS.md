# Tests procedure

## common rules

- handler tests should live in tests/, one file per handler file (tests/storage.rs for src/handlers/storage.rs), using the helpers of tests/common and the fixture of chimitheque_db
- tests of private functions live next to their file, with the suffix _tests (src/lib_tests.rs for src/lib.rs), using src/test_utils.rs
- test should use a unique database name per test, and never setting BYPASS_AUTH
- expected error codes are 403 when the rules refuse, 400 for invalid data or an unknown reference, 500 never expected
- exception: a JSON body that can not be read into the handler type (e.g. an unknown enum value, a missing required field) is rejected by axum before the handler, with 422
- invalid requests are rejected with 400, never modified by the handlers: e.g. an id in the body of a create, an id in the body of an update that is not the one of the path, a missing list (entities, permissions, managers), a permission outside the entities of the person
- except the fields the server owns, whose body value is ignored (the owner person of a storage or a product is the requester, the computed fields like full paths and counts), and the normalization of valid data (trimmed text, lowercase email, duplicates merged)
- do not tests the _old handlers
- tests should be performed with 1 admin, manager(s) and users
- for users we should test every possible user permission
- expected status code must be tested
- the denied and authorized access must be tested

## get handlers

- the number of total results given the person profile (admin, manager, user) must be tested
- possible query parameters and limits must be tested

## post/patch/delete handlers (create, update, delete)

- correct and incorrect data must be tested, look at the handlers checks to see what must be tested
- for create, update and delete handlers, the result must be tested, ie that the ressource has been created, updated or deleted
