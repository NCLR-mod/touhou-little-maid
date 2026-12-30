# Original Gomoku turn and feedback restoration

Reference: TartaricAcid/TouhouLittleMaid, pinned commit
8a3ac5e9eacf0c6d63adf8832949f3ce81484fe6 (public source reference, independently
verified Git blobs):

- BlockGomoku.java: 0f7e40c72bad84ed0df67ee091aa388d2d5a3ac0
- TileEntityGomoku.java: e8c4d691251f2a540db821086672e7b1e8509f97
- GomokuToServerMessage.java: c1017d9e36aa08f47fdcc570431ea103495ee12f
- MaidGameRecordManager.java: 75bd1e8247112f496946be818f2941457833b6eb
- Type.java: f019756b2f9ab1c3e8c3d7441aaaeb18e820db64
- MaidGomokuAI.java: b5248a1428d7731b4850b7837f889a2dbfaa65c1

Original game stores the turn and latest cell, rejects second moves while AI
is thinking, marks the last move, swings when the maid plays, and signals
a rank promotion only when the owner's victory crosses the rank threshold.
The original source sends the AI computation to the client. This port
instead retains its own existing bounded, deterministic four-rank negamax,
implemented as resumable server-side search with exactly the prior ordering
and search budgets. The owner's valid move commits first to the existing
entity attachment; AI result commits separately. Pending turns resume from
the saved board when reopened, with a UUID/owner/state-bound transient job.
No external data, new item IDs or inventory changes. Invalid repeated
clicks cannot change the board. Reset clears the turn and latest cell,
but preserves learned rank. Recent cell highlights are synced via the
existing status stack; only the current authorized reachable owner's
menu advances the AI (32 operations per visit, rotating at most two
boards per 10 ticks in each dimension). Native swing, vanilla wood
hit and heart effects are adaptations, not the precise Java asset effects.

Windows native timing is not iOS FPS: prior synchronous worst search
23.4358 ms; cooperative worst slice 2.2314 ms on 36 seeded rank-4
native unoptimized searches. Total CPU for the sampled searches is
essentially unchanged (698.7262 vs 699.4262 ms), with delayed response
over ticks. All moves matched the previous search oracle. No physical
3x3 Gomoku block, original game sit/pose, full original AI implementation,
or picnic basket/mat is claimed by this release. Real NCLR iOS play,
menu synchronization, reopen/restart and particle visibility require testing.
