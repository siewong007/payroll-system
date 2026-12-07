------------------------- MODULE BackgroundJobLease -------------------------
EXTENDS Naturals, FiniteSets

CONSTANTS Workers, Keys

VARIABLES jobState, owner, leaseEpoch, workerEpoch, workerKey, heartbeatCount, lastWriterEpoch

vars == <<jobState, owner, leaseEpoch, workerEpoch, workerKey, heartbeatCount, lastWriterEpoch>>

JobStates == {"None", "Pending", "Running", "Succeeded", "Failed"}

Init ==
  /\ jobState = [k \in Keys |-> "None"]
  /\ owner = [k \in Keys |-> "NONE"]
  /\ leaseEpoch = [k \in Keys |-> 0]
  /\ workerEpoch = [w \in Workers |-> 0]
  /\ workerKey = [w \in Workers |-> "NONE"]
  /\ heartbeatCount = [k \in Keys |-> 0]
  /\ lastWriterEpoch = [k \in Keys |-> 0]

Enqueue(k) ==
  /\ jobState[k] \in {"None", "Succeeded", "Failed"}
  /\ jobState' = [jobState EXCEPT ![k] = "Pending"]
  /\ owner' = [owner EXCEPT ![k] = "NONE"]
  /\ heartbeatCount' = [heartbeatCount EXCEPT ![k] = 0]
  /\ lastWriterEpoch' = [lastWriterEpoch EXCEPT ![k] = 0]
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
  /\ heartbeatCount' = [heartbeatCount EXCEPT ![k] = 0]
  /\ lastWriterEpoch' = [lastWriterEpoch EXCEPT ![k] = 0]

HeartbeatRenew(w) ==
  /\ workerKey[w] \in Keys
  /\ LET k == workerKey[w] IN
       /\ heartbeatCount[k] < 3
       /\ IF jobState[k] = "Running" /\ owner[k] = w /\ leaseEpoch[k] = workerEpoch[w]
          THEN /\ heartbeatCount' = [heartbeatCount EXCEPT ![k] = heartbeatCount[k] + 1]
               /\ lastWriterEpoch' = [lastWriterEpoch EXCEPT ![k] = workerEpoch[w]]
          ELSE /\ UNCHANGED <<heartbeatCount, lastWriterEpoch>>
       /\ UNCHANGED <<jobState, owner, leaseEpoch, workerEpoch, workerKey>>

ReapExpiredLease(k) ==
  /\ jobState[k] = "Running"
  /\ jobState' = [jobState EXCEPT ![k] = "Pending"]
  /\ owner' = [owner EXCEPT ![k] = "NONE"]
  /\ UNCHANGED <<leaseEpoch, workerEpoch, workerKey, heartbeatCount, lastWriterEpoch>>

CompleteFenced(w, succeeded) ==
  /\ workerKey[w] \in Keys
  /\ LET k == workerKey[w] IN
       /\ IF jobState[k] = "Running" /\ owner[k] = w /\ leaseEpoch[k] = workerEpoch[w]
          THEN /\ jobState' = [jobState EXCEPT ![k] = IF succeeded THEN "Succeeded" ELSE "Failed"]
               /\ lastWriterEpoch' = [lastWriterEpoch EXCEPT ![k] = workerEpoch[w]]
          ELSE /\ jobState' = jobState
               /\ lastWriterEpoch' = lastWriterEpoch
       /\ workerKey' = [workerKey EXCEPT ![w] = "NONE"]
       /\ UNCHANGED <<owner, leaseEpoch, workerEpoch, heartbeatCount>>

Next ==
  \/ \E k \in Keys : Enqueue(k) \/ ReapExpiredLease(k)
  \/ \E k \in Keys, w \in Workers : Claim(k, w)
  \/ \E w \in Workers : HeartbeatRenew(w) \/ CompleteFenced(w, TRUE) \/ CompleteFenced(w, FALSE)

Spec == Init /\ [][Next]_vars

TypeInvariant ==
  /\ jobState \in [Keys -> JobStates]
  /\ owner \in [Keys -> Workers \cup {"NONE"}]
  /\ leaseEpoch \in [Keys -> 0..4]
  /\ workerEpoch \in [Workers -> 0..4]
  /\ workerKey \in [Workers -> Keys \cup {"NONE"}]
  /\ heartbeatCount \in [Keys -> 0..3]
  /\ lastWriterEpoch \in [Keys -> 0..4]

FencedRunningOwner ==
  \A k \in Keys :
    jobState[k] = "Running" => owner[k] \in Workers

AtMostOneActiveOwner ==
  \A k \in Keys :
    jobState[k] = "Running" => Cardinality({w \in Workers : owner[k] = w}) = 1

StaleWorkerCannotCorruptState ==
  /\ \A w \in Workers :
       (workerKey[w] \in Keys /\ workerEpoch[w] < leaseEpoch[workerKey[w]]) =>
         owner[workerKey[w]] # w
  /\ \A k \in Keys :
       lastWriterEpoch[k] = 0 \/ lastWriterEpoch[k] = leaseEpoch[k]

=============================================================================
