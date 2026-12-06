---------------------- MODULE AttendanceDeviceRotation ----------------------
EXTENDS FiniteSets

CONSTANTS Keys

VARIABLES enrolledOnce, keyState, checkedIn, onBreak

vars == <<enrolledOnce, keyState, checkedIn, onBreak>>

KeyStates == {"None", "Pending", "Approved", "Revoked"}

Init ==
  /\ enrolledOnce = FALSE
  /\ keyState = [k \in Keys |-> "None"]
  /\ checkedIn = FALSE
  /\ onBreak = FALSE

EnrollPending(k) ==
  /\ keyState[k] = "None"
  /\ keyState' = [keyState EXCEPT ![k] = "Pending"]
  /\ UNCHANGED <<enrolledOnce, checkedIn, onBreak>>

HrApprove(k) ==
  /\ keyState[k] = "Pending"
  /\ enrolledOnce' = TRUE
  /\ keyState' = [j \in Keys |->
        IF j = k THEN "Approved"
        ELSE IF keyState[j] = "Approved" THEN "Revoked"
        ELSE keyState[j]]
  /\ UNCHANGED <<checkedIn, onBreak>>

CheckInWithApproved(k) ==
  /\ ~checkedIn
  /\ keyState[k] = "Approved"
  /\ checkedIn' = TRUE
  /\ onBreak' = FALSE
  /\ UNCHANGED <<enrolledOnce, keyState>>

StartBreak ==
  /\ checkedIn
  /\ ~onBreak
  /\ onBreak' = TRUE
  /\ UNCHANGED <<enrolledOnce, keyState, checkedIn>>

EndBreak ==
  /\ checkedIn
  /\ onBreak
  /\ onBreak' = FALSE
  /\ UNCHANGED <<enrolledOnce, keyState, checkedIn>>

CheckOut ==
  /\ checkedIn
  /\ checkedIn' = FALSE
  /\ onBreak' = FALSE
  /\ UNCHANGED <<enrolledOnce, keyState>>

Next ==
  \/ \E k \in Keys : EnrollPending(k) \/ HrApprove(k) \/ CheckInWithApproved(k)
  \/ StartBreak \/ EndBreak \/ CheckOut

Spec == Init /\ [][Next]_vars

TypeInvariant ==
  /\ enrolledOnce \in BOOLEAN
  /\ keyState \in [Keys -> KeyStates]
  /\ checkedIn \in BOOLEAN
  /\ onBreak \in BOOLEAN

AtMostOneApprovedKey ==
  Cardinality({k \in Keys : keyState[k] = "Approved"}) <= 1

BreakOnlyWhileCheckedIn ==
  onBreak => checkedIn

=============================================================================
