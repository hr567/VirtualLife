# Recorded public checkpoints

These are the original UTF-8 saves from `output/life-probes/activities/` used
by the battle, Firebee, reward, spirit and fortune regressions. Each file
matches the source digest and the exact payload of its recorded browser
scenario. The tests also pin the relevant checksums or exported bytes.

`export_web_scenarios` restores each save and checks that saving again produces
identical bytes before publishing it as `recorded-<name>`. Use these IDs for
assertions about a specific turn, animation or audio recording. Use
`activity-<name>` to exercise the current public walkthrough. Advancing the
walkthrough can change earlier choices, sequence numbers and RNG state even
when the activity name stays the same.

Keep the original serialization, including the absence of a trailing newline.
Do not regenerate these files as part of the normal walkthrough.
