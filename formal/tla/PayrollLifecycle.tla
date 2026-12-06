------------------------- MODULE PayrollLifecycle -------------------------
EXTENDS Naturals

CONSTANTS Actors, Months

VARIABLES runState, submitter, approver

vars == <<runState, submitter, approver>>

States == {"Absent", "Processed", "PendingApproval", "Approved", "Paid", "Cancelled"}

Init ==
  /\ runState = [m \in Months |-> "Absent"]
  /\ submitter = [m \in Months |-> "NONE"]
  /\ approver = [m \in Months |-> "NONE"]

CreateProcessed(m) ==
  /\ runState[m] \in {"Absent", "Cancelled"}
  /\ runState' = [runState EXCEPT ![m] = "Processed"]
  /\ submitter' = [submitter EXCEPT ![m] = "NONE"]
  /\ approver' = [approver EXCEPT ![m] = "NONE"]

Submit(m, u) ==
  /\ runState[m] = "Processed"
  /\ runState' = [runState EXCEPT ![m] = "PendingApproval"]
  /\ submitter' = [submitter EXCEPT ![m] = u]
  /\ UNCHANGED approver

Approve(m, u) ==
  /\ runState[m] = "PendingApproval"
  /\ u # submitter[m]
  /\ runState' = [runState EXCEPT ![m] = "Approved"]
  /\ approver' = [approver EXCEPT ![m] = u]
  /\ UNCHANGED submitter

MarkPaid(m) ==
  /\ runState[m] = "Approved"
  /\ runState' = [runState EXCEPT ![m] = "Paid"]
  /\ UNCHANGED <<submitter, approver>>

Cancel(m) ==
  /\ runState[m] \in {"Processed", "PendingApproval"}
  /\ \A k \in Months : k > m => runState[k] \in {"Absent", "Cancelled"}
  /\ runState' = [runState EXCEPT ![m] = "Cancelled"]
  /\ submitter' = [submitter EXCEPT ![m] = "NONE"]
  /\ approver' = [approver EXCEPT ![m] = "NONE"]

Next ==
  \/ \E m \in Months : CreateProcessed(m) \/ MarkPaid(m) \/ Cancel(m)
  \/ \E m \in Months, u \in Actors : Submit(m, u) \/ Approve(m, u)

Spec == Init /\ [][Next]_vars

TypeInvariant ==
  /\ runState \in [Months -> States]
  /\ submitter \in [Months -> Actors \cup {"NONE"}]
  /\ approver \in [Months -> Actors \cup {"NONE"}]

SoDInvariant ==
  \A m \in Months :
    runState[m] \in {"Approved", "Paid"} =>
      /\ submitter[m] # "NONE"
      /\ approver[m] # "NONE"
      /\ submitter[m] # approver[m]

=============================================================================
