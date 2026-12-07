----------------------- MODULE RefreshTokenRotation -----------------------
EXTENDS Naturals, FiniteSets

CONSTANTS Users, Tokens

VARIABLES userActive, tokenOwner, tokenState, familyRevoked, passwordVersion, issuedTokenVer

vars == <<userActive, tokenOwner, tokenState, familyRevoked, passwordVersion, issuedTokenVer>>

TokenStates == {"Unused", "Active", "Used", "Revoked"}

Init ==
  /\ userActive = [u \in Users |-> TRUE]
  /\ tokenOwner = [t \in Tokens |-> "NONE"]
  /\ tokenState = [t \in Tokens |-> "Unused"]
  /\ familyRevoked = [u \in Users |-> FALSE]
  /\ passwordVersion = [u \in Users |-> 1]
  /\ issuedTokenVer = [t \in Tokens |-> 0]

\* Models unified-TX login session issuance (`issue_session_for_login`):
\* checks active account + submitted password version against current hash atomically.
AttemptLoginWithVersion(u, submittedVer, t) ==
  /\ submittedVer \in 1..3
  /\ userActive[u]
  /\ submittedVer = passwordVersion[u]
  /\ tokenState[t] = "Unused"
  /\ tokenOwner' = [tokenOwner EXCEPT ![t] = u]
  /\ tokenState' = [x \in Tokens |->
        IF x = t THEN "Active"
        ELSE IF tokenOwner[x] = u /\ tokenState[x] = "Active" THEN "Revoked"
        ELSE tokenState[x]]
  /\ issuedTokenVer' = [issuedTokenVer EXCEPT ![t] = submittedVer]
  /\ familyRevoked' = [familyRevoked EXCEPT ![u] = FALSE]
  /\ UNCHANGED <<userActive, passwordVersion>>

RotateSuccess(tOld, tNew) ==
  /\ tokenState[tOld] = "Active"
  /\ tokenState[tNew] = "Unused"
  /\ tOld # tNew
  /\ LET u == tokenOwner[tOld] IN
       /\ u \in Users
       /\ userActive[u]
       /\ ~familyRevoked[u]
       /\ issuedTokenVer[tOld] = passwordVersion[u]
       /\ tokenOwner' = [tokenOwner EXCEPT ![tNew] = u]
       /\ tokenState' = [tokenState EXCEPT ![tOld] = "Used", ![tNew] = "Active"]
       /\ issuedTokenVer' = [issuedTokenVer EXCEPT ![tNew] = issuedTokenVer[tOld]]
       /\ UNCHANGED <<userActive, familyRevoked, passwordVersion>>

ReplayUsedToken(t) ==
  /\ tokenState[t] = "Used"
  /\ LET u == tokenOwner[t] IN
       /\ u \in Users
       /\ familyRevoked' = [familyRevoked EXCEPT ![u] = TRUE]
       /\ tokenState' = [x \in Tokens |->
            IF tokenOwner[x] = u /\ tokenState[x] = "Active" THEN "Revoked"
            ELSE tokenState[x]]
       /\ UNCHANGED <<userActive, tokenOwner, passwordVersion, issuedTokenVer>>

ChangePassword(u) ==
  /\ userActive[u]
  /\ passwordVersion[u] < 3
  /\ passwordVersion' = [passwordVersion EXCEPT ![u] = passwordVersion[u] + 1]
  /\ familyRevoked' = [familyRevoked EXCEPT ![u] = TRUE]
  /\ tokenState' = [x \in Tokens |->
        IF tokenOwner[x] = u /\ tokenState[x] = "Active" THEN "Revoked"
        ELSE tokenState[x]]
  /\ UNCHANGED <<userActive, tokenOwner, issuedTokenVer>>

ArchiveUser(u) ==
  /\ userActive[u]
  /\ userActive' = [userActive EXCEPT ![u] = FALSE]
  /\ familyRevoked' = [familyRevoked EXCEPT ![u] = TRUE]
  /\ tokenState' = [x \in Tokens |->
        IF tokenOwner[x] = u /\ tokenState[x] \in {"Active"} THEN "Revoked"
        ELSE tokenState[x]]
  /\ UNCHANGED <<tokenOwner, passwordVersion, issuedTokenVer>>

Next ==
  \/ \E u \in Users, v \in 1..3, t \in Tokens : AttemptLoginWithVersion(u, v, t)
  \/ \E t1, t2 \in Tokens : RotateSuccess(t1, t2)
  \/ \E t \in Tokens : ReplayUsedToken(t)
  \/ \E u \in Users : ChangePassword(u) \/ ArchiveUser(u)

Spec == Init /\ [][Next]_vars

TypeInvariant ==
  /\ userActive \in [Users -> BOOLEAN]
  /\ tokenOwner \in [Tokens -> Users \cup {"NONE"}]
  /\ tokenState \in [Tokens -> TokenStates]
  /\ familyRevoked \in [Users -> BOOLEAN]
  /\ passwordVersion \in [Users -> 1..3]
  /\ issuedTokenVer \in [Tokens -> 0..3]

ArchivedHasNoActiveToken ==
  \A u \in Users, t \in Tokens :
    (~userActive[u] /\ tokenOwner[t] = u) => tokenState[t] # "Active"

RevokedFamilyHasNoActiveToken ==
  \A u \in Users, t \in Tokens :
    (familyRevoked[u] /\ tokenOwner[t] = u) => tokenState[t] # "Active"

AtMostOneActivePerUser ==
  \A u \in Users :
    Cardinality({t \in Tokens : tokenOwner[t] = u /\ tokenState[t] = "Active"}) <= 1

StalePasswordCannotIssueToken ==
  \A t \in Tokens :
    tokenState[t] = "Active" =>
      LET u == tokenOwner[t] IN
        /\ u \in Users
        /\ issuedTokenVer[t] = passwordVersion[u]

=============================================================================
