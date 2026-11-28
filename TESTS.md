# Tests procedure

## common rules

- tests should live in the test module of each handler file, using src/test_utils.rs and the fixture of chimitheque_db
- test should use a unique database name per test, and never setting BYPASS_AUTH
- expected error codes are 403 when the rules refuse, 400 for invalid data or an unknown reference, 500 never expected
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
