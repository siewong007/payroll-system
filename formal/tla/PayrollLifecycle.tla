------------------------- MODULE PayrollLifecycle -------------------------
EXTENDS Naturals

CONSTANTS Actors, Months

VARIABLES runState, submitter, approver, chronologicalViolation

vars == <<runState, submitter, approver, chronologicalViolation>>

States == {"Absent", "Processed", "PendingApproval", "Approved", "Paid", "Cancelled"}

Init ==
  /\ runState = [m \in Months |-> "Absent"]
  /\ submitter = [m \in Months |-> "NONE"]
  /\ approver = [m \in Months |-> "NONE"]
  /\ chronologicalViolation = FALSE

CreateProcessed(m) ==
  /\ runState[m] \in {"Absent", "Cancelled"}
  /\ runState' = [runState EXCEPT ![m] = "Processed"]
  /\ submitter' = [submitter EXCEPT ![m] = "NONE"]
  /\ approver' = [approver EXCEPT ![m] = "NONE"]
  /\ UNCHANGED chronologicalViolation

Submit(m, u) ==
  /\ runState[m] = "Processed"
  /\ runState' = [runState EXCEPT ![m] = "PendingApproval"]
  /\ submitter' = [submitter EXCEPT ![m] = u]
  /\ UNCHANGED <<approver, chronologicalViolation>>

ReturnForChanges(m) ==
  /\ runState[m] = "PendingApproval"
  /\ runState' = [runState EXCEPT ![m] = "Processed"]
  /\ submitter' = [submitter EXCEPT ![m] = "NONE"]
  /\ approver' = [approver EXCEPT ![m] = "NONE"]
  /\ UNCHANGED chronologicalViolation

Approve(m, u) ==
  /\ runState[m] = "PendingApproval"
  /\ u # submitter[m]
  /\ runState' = [runState EXCEPT ![m] = "Approved"]
  /\ approver' = [approver EXCEPT ![m] = u]
  /\ UNCHANGED <<submitter, chronologicalViolation>>

MarkPaid(m) ==
  /\ runState[m] = "Approved"
  /\ runState' = [runState EXCEPT ![m] = "Paid"]
  /\ UNCHANGED <<submitter, approver, chronologicalViolation>>

Cancel(m) ==
  /\ runState[m] \in {"Processed", "PendingApproval"}
  /\ \A k \in Months : k > m => runState[k] \in {"Absent", "Cancelled"}
  /\ runState' = [runState EXCEPT ![m] = "Cancelled"]
  /\ submitter' = [submitter EXCEPT ![m] = "NONE"]
  /\ approver' = [approver EXCEPT ![m] = "NONE"]
  /\ chronologicalViolation' = chronologicalViolation \/
       \E k \in Months : k > m /\ runState[k] \notin {"Absent", "Cancelled"}

ReversePaid(m) ==
  /\ runState[m] = "Paid"
  /\ \A k \in Months : k > m => runState[k] \in {"Absent", "Cancelled"}
  /\ runState' = [runState EXCEPT ![m] = "Cancelled"]
  /\ submitter' = [submitter EXCEPT ![m] = "NONE"]
  /\ approver' = [approver EXCEPT ![m] = "NONE"]
  /\ chronologicalViolation' = chronologicalViolation \/
       \E k \in Months : k > m /\ runState[k] \notin {"Absent", "Cancelled"}

Next ==
  \/ \E m \in Months :
       CreateProcessed(m) \/ ReturnForChanges(m) \/ MarkPaid(m) \/ Cancel(m) \/ ReversePaid(m)
  \/ \E m \in Months, u \in Actors : Submit(m, u) \/ Approve(m, u)

Spec == Init /\ [][Next]_vars

TypeInvariant ==
  /\ runState \in [Months -> States]
  /\ submitter \in [Months -> Actors \cup {"NONE"}]
  /\ approver \in [Months -> Actors \cup {"NONE"}]
  /\ chronologicalViolation \in BOOLEAN

SoDInvariant ==
  \A m \in Months :
    runState[m] \in {"Approved", "Paid"} =>
      /\ submitter[m] # "NONE"
      /\ approver[m] # "NONE"
      /\ submitter[m] # approver[m]

ChronologicalCancellation == ~chronologicalViolation

=============================================================================
