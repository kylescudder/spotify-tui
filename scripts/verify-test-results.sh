#!/bin/sh
# Fails a test run that passed for the wrong reasons.
#
# Usage: verify-test-results.sh <cargo-test-log> <minimum-passed>
#
# `cargo test` exits 0 when tests are ignored, filtered out or missing, so a
# typo in a filter or an `#[ignore]` can quietly turn a suite into "0 passed".
# This reads every libtest summary line in the log and fails if any test
# failed, was ignored or was filtered out, or if fewer than <minimum-passed>
# tests passed in total. Raise the minimum when adding tests; never lower it to
# make a run pass.
set -eu

if [ "$#" -ne 2 ]; then
  echo "usage: $0 <cargo-test-log> <minimum-passed>" >&2
  exit 64
fi

log=$1
minimum=$2

if [ ! -f "$log" ]; then
  echo "error: test log '$log' does not exist" >&2
  exit 1
fi

awk -v minimum="$minimum" '
  /^test result: / {
    summaries++
    for (field = 1; field <= NF; field++) {
      value = $(field - 1) + 0
      if ($field ~ /^passed;?$/) passed += value
      if ($field ~ /^failed;?$/) failed += value
      if ($field ~ /^ignored;?$/) ignored += value
      if ($field == "filtered") filtered += value
    }
  }
  END {
    printf "test summaries: %d; passed: %d; failed: %d; ignored: %d; filtered out: %d; minimum: %d\n",
      summaries, passed, failed, ignored, filtered, minimum
    status = 0
    if (summaries == 0) { print "error: no test summaries found; did the tests run?"; status = 1 }
    if (failed > 0) { print "error: tests failed"; status = 1 }
    if (ignored > 0) { print "error: tests were ignored; run or delete them"; status = 1 }
    if (filtered > 0) { print "error: tests were filtered out; run the whole suite"; status = 1 }
    if (passed < minimum) {
      printf "error: only %d tests passed, below the minimum of %d; were tests removed?\n", passed, minimum
      status = 1
    }
    exit status
  }
' "$log"
