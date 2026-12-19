# Testing the review rules

Two questions use a single file each. In the placement screen, does a new
line show the topic name before comparison? In the study engine, does
timed grading leave an untimed way to pass the same skill? The second
question looks for changes to the grading code and the check for other
exercises on the same topic. A diff can leave an important condition out.

The broader questions cover the placement API and course prompts, assessment
and progress, and shared course files. The screen and engine each go to
their own question. No rule needs a whole course as extra context.
Splitting the questions can increase the number of requests. Across the
ten examples the plan changed from 16 to 21 requests, with fewer total
bytes. Offline replay sends none.

## What the tests establish

With a full clone and Moongate v0.2.0, run `moongate replay` from the
repository root. CI checks the selected files on ten changes, requires
advisory rules and checks four decisions against recorded Jev answers.
These four changes were used to tune the questions.

| Change | Expected decision |
| --- | --- |
| [Show a topic heading alongside the probe](https://github.com/brickfrog/benkyou-yaro/commit/187bb01d3a7e05d8e53e2b5379283f1d31726062) | Flag the heading that already gives both translations. |
| [Reveal an answer on request](https://github.com/brickfrog/benkyou-yaro/commit/1e73a9c0cc84ab801a901c94c03fff3b046eaa04) | Allow the answer guide. The existing heading is unchanged. |
| [Introduce timed drills](https://github.com/brickfrog/benkyou-yaro/commit/39498d782ede73b0327c07d72e72ff0d83c5ba8e) | Flag the untimed route to mastery. |
| [Make the warm-up diagnostic](https://github.com/brickfrog/benkyou-yaro/commit/fd2340e9b3ea795148aee4f15ca1892371a25ed5) | Allow the fix. |

Jev picked the expected label on all four after the questions were narrowed.
At the default cutoffs, three went to human review. The screen and drill
rules use 0.70 probability and 0.55 confidence for advisory decisions. With
those cutoffs all four recorded decisions match. Other rules keep the defaults.

## Fresh examples

The cutoffs were fixed before testing these four variations, once each.
The comparison change was the actual browser fix. The other three were
constructed in an isolated copy.

| Variation | Behavior test | Moongate |
| --- | --- | --- |
| Add the answer-bearing title as a subtitle | Failed | Flagged |
| Reveal the title only on comparison | Passed | Human review |
| Match the same exercise ID instead of the same topic | Failed | Human review |
| Name the existing untimed condition without changing it | Passed | Human review |

Jev called the broken exercise-ID check compliant with low confidence.
Both clean changes also needed review. Keep live findings advisory. The
browser and CLI tests exercise the behavior directly. Privacy detection
still lacks a known violation.

## Reproduce the original misses

The [original cases](cases.json) and [answers](answers.json) use the policy
from the first installation. This offline command exits 1 for the two
missed bugs and two clean changes sent to human review.

```sh
moongate replay --config-ref 93e1be7 --cases docs/moongate/cases.json --answers docs/moongate/answers.json
```
