----------------------- MODULE RefreshTokenRotation -----------------------
EXTENDS FiniteSets

CONSTANTS Users, Tokens

VARIABLES userActive, tokenOwner, tokenState, familyRevoked

vars == <<userActive, tokenOwner, tokenState, familyRevoked>>

TokenStates == {"Unused", "Active", "Used", "Revoked"}

Init ==
  /\ userActive = [u \in Users |-> TRUE]
  /\ tokenOwner = [t \in Tokens |-> "NONE"]
  /\ tokenState = [t \in Tokens |-> "Unused"]
  /\ familyRevoked = [u \in Users |-> FALSE]

IssueLogin(u, t) ==
  /\ userActive[u]
  /\ tokenState[t] = "Unused"
  /\ tokenOwner' = [tokenOwner EXCEPT ![t] = u]
  /\ tokenState' = [x \in Tokens |->
        IF x = t THEN "Active"
        ELSE IF tokenOwner[x] = u /\ tokenState[x] = "Active" THEN "Revoked"
        ELSE tokenState[x]]
  /\ familyRevoked' = [familyRevoked EXCEPT ![u] = FALSE]
  /\ UNCHANGED userActive

RotateSuccess(tOld, tNew) ==
  /\ tokenState[tOld] = "Active"
  /\ tokenState[tNew] = "Unused"
  /\ tOld # tNew
  /\ LET u == tokenOwner[tOld] IN
       /\ u \in Users
       /\ userActive[u]
       /\ ~familyRevoked[u]
       /\ tokenOwner' = [tokenOwner EXCEPT ![tNew] = u]
       /\ tokenState' = [tokenState EXCEPT ![tOld] = "Used", ![tNew] = "Active"]
       /\ UNCHANGED <<userActive, familyRevoked>>

ReplayUsedToken(t) ==
  /\ tokenState[t] = "Used"
  /\ LET u == tokenOwner[t] IN
       /\ u \in Users
       /\ familyRevoked' = [familyRevoked EXCEPT ![u] = TRUE]
       /\ tokenState' = [x \in Tokens |->
            IF tokenOwner[x] = u /\ tokenState[x] = "Active" THEN "Revoked"
            ELSE tokenState[x]]
       /\ UNCHANGED <<userActive, tokenOwner>>

ArchiveUser(u) ==
  /\ userActive[u]
  /\ userActive' = [userActive EXCEPT ![u] = FALSE]
  /\ familyRevoked' = [familyRevoked EXCEPT ![u] = TRUE]
  /\ tokenState' = [x \in Tokens |->
        IF tokenOwner[x] = u /\ tokenState[x] \in {"Active"} THEN "Revoked"
        ELSE tokenState[x]]
  /\ UNCHANGED tokenOwner

Next ==
  \/ \E u \in Users, t \in Tokens : IssueLogin(u, t)
  \/ \E t1, t2 \in Tokens : RotateSuccess(t1, t2)
  \/ \E t \in Tokens : ReplayUsedToken(t)
  \/ \E u \in Users : ArchiveUser(u)

Spec == Init /\ [][Next]_vars

TypeInvariant ==
  /\ userActive \in [Users -> BOOLEAN]
  /\ tokenOwner \in [Tokens -> Users \cup {"NONE"}]
  /\ tokenState \in [Tokens -> TokenStates]
  /\ familyRevoked \in [Users -> BOOLEAN]

ArchivedHasNoActiveToken ==
  \A u \in Users, t \in Tokens :
    (~userActive[u] /\ tokenOwner[t] = u) => tokenState[t] # "Active"

RevokedFamilyHasNoActiveToken ==
  \A u \in Users, t \in Tokens :
    (familyRevoked[u] /\ tokenOwner[t] = u) => tokenState[t] # "Active"

AtMostOneActivePerUser ==
  \A u \in Users :
    Cardinality({t \in Tokens : tokenOwner[t] = u /\ tokenState[t] = "Active"}) <= 1

=============================================================================
