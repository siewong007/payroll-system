------------------------- MODULE BackgroundJobLease -------------------------
EXTENDS Naturals, FiniteSets

CONSTANTS Workers, Keys

VARIABLES jobState, owner, leaseEpoch, workerEpoch, workerKey

vars == <<jobState, owner, leaseEpoch, workerEpoch, workerKey>>

JobStates == {"None", "Pending", "Running", "Succeeded", "Failed"}

Init ==
  /\ jobState = [k \in Keys |-> "None"]
  /\ owner = [k \in Keys |-> "NONE"]
  /\ leaseEpoch = [k \in Keys |-> 0]
  /\ workerEpoch = [w \in Workers |-> 0]
  /\ workerKey = [w \in Workers |-> "NONE"]

Enqueue(k) ==
  /\ jobState[k] \in {"None", "Succeeded", "Failed"}
  /\ jobState' = [jobState EXCEPT ![k] = "Pending"]
  /\ owner' = [owner EXCEPT ![k] = "NONE"]
  /\ UNCHANGED <<leaseEpoch, workerEpoch, workerKey>>

Claim(k, w) ==
  /\ jobState[k] = "Pending"
  /\ workerKey[w] = "NONE"
  /\ leaseEpoch[k] < 4
  /\ leaseEpoch' = [leaseEpoch EXCEPT ![k] = leaseEpoch[k] + 1]
  /\ jobState' = [jobState EXCEPT ![k] = "Running"]
  /\ owner' = [owner EXCEPT ![k] = w]
  /\ workerKey' = [workerKey EXCEPT ![w] = k]
  /\ workerEpoch' = [workerEpoch EXCEPT ![w] = leaseEpoch[k] + 1]

ReapExpiredLease(k) ==
  /\ jobState[k] = "Running"
  /\ jobState' = [jobState EXCEPT ![k] = "Pending"]
  /\ owner' = [owner EXCEPT ![k] = "NONE"]
  /\ UNCHANGED <<leaseEpoch, workerEpoch, workerKey>>

CompleteFenced(w, succeeded) ==
  /\ workerKey[w] \in Keys
  /\ LET k == workerKey[w] IN
       /\ IF jobState[k] = "Running" /\ owner[k] = w /\ leaseEpoch[k] = workerEpoch[w]
          THEN jobState' = [jobState EXCEPT ![k] = IF succeeded THEN "Succeeded" ELSE "Failed"]
          ELSE jobState' = jobState
       /\ workerKey' = [workerKey EXCEPT ![w] = "NONE"]
       /\ UNCHANGED <<owner, leaseEpoch, workerEpoch>>

Next ==
  \/ \E k \in Keys : Enqueue(k) \/ ReapExpiredLease(k)
  \/ \E k \in Keys, w \in Workers : Claim(k, w)
  \/ \E w \in Workers : CompleteFenced(w, TRUE) \/ CompleteFenced(w, FALSE)

Spec == Init /\ [][Next]_vars

TypeInvariant ==
  /\ jobState \in [Keys -> JobStates]
  /\ owner \in [Keys -> Workers \cup {"NONE"}]
  /\ leaseEpoch \in [Keys -> 0..4]
  /\ workerEpoch \in [Workers -> 0..4]
  /\ workerKey \in [Workers -> Keys \cup {"NONE"}]

FencedRunningOwner ==
  \A k \in Keys :
    jobState[k] = "Running" => owner[k] \in Workers

AtMostOneActiveOwner ==
  \A k \in Keys :
    jobState[k] = "Running" => Cardinality({w \in Workers : owner[k] = w}) = 1

=============================================================================
