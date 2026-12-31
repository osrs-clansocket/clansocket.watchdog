package constants

const ProtocolVersion = 1

const (
	FieldType    = "type"
	FieldPayload = "payload"
)

const (
	TypeWelcome         = "welcome"
	TypeIdentityOK      = "identity_ok"
	TypeReidentify      = "reidentify"
	TypeError           = "error"
	TypeClanReminder    = "clan_reminder"
	TypeBroadcast       = "broadcast"
	TypeClanConfigPush  = "clan_config_push"
	TypeClanConfigReq   = "clan_config_request"
	TypeRSNVerifyReq    = "rsn_verify_request"
	TypeRSNVerifyCancel = "rsn_verify_cancelled"
	TypeClaimReq        = "claim_consent_request"
	TypeClaimCancel     = "claim_consent_cancelled"
	TypeAck             = "ack"
	TypeRefused         = "refused"
)

const (
	ResendPause    = "pause"
	ResendIdentity = "identity"
	ResendNever    = "never"
)

const (
	TypeHello             = "hello"
	TypeBatch             = "batch"
	TypeRSNVerifyResponse = "rsn_verify_response"
	TypeClaimResponse     = "claim_consent_response"
	TypeIdentity          = "identity"
	TypeLoginState        = "login_state"
)

const (
	TypeAuth        = "auth"
	TypeChallenge   = "challenge"
	TypeProof       = "proof"
	TypeAuthOK      = "auth_ok"
	TypeAuthFail    = "auth_fail"
	TypeEvent       = "event"
	TypeSubscribe   = "subscribe"
	TypeUnsubscribe = "unsubscribe"
)

const (
	StateLoggedIn    = "LOGGED_IN"
	StateLoginScreen = "LOGIN_SCREEN"
)

const (
	ActionConfirm = "confirm"
	ActionReject  = "reject"
)

const (
	FieldSessionID      = "sessionId"
	FieldClanName       = "clanName"
	FieldReason         = "reason"
	FieldRequestID      = "requestId"
	FieldRequestingName = "requestingDisplayName"
	FieldRequestedRSN   = "requestedRsn"
	FieldRequestedClan  = "requestedClanName"
	FieldExpiresAt      = "expiresAt"
	FieldMessage        = "message"
	FieldRSN            = "rsn"
	FieldAccountHash    = "accountHash"
	FieldGrant          = "grant"
	FieldNonce          = "nonce"
	FieldSignature      = "signature"
	FieldEvent          = "event"
	FieldID             = "id"
	FieldData           = "data"
	FieldEvents         = "events"
	FieldDelivered      = "delivered"
	FieldConfirmedBy    = "confirmedBy"
	FieldClanRank       = "clanRank"
	FieldClanProof      = "clanProof"
	FieldRevoked        = "revoked"
	FieldClosed         = "closed"
	FieldSeq            = "seq"
	FieldResend         = "resend"
)

const (
	HeaderGrant     = "X-ClanSocket-Grant"
	HeaderTimestamp = "X-ClanSocket-Timestamp"
	HeaderSignature = "X-ClanSocket-Signature"
	HeaderClient    = "X-Clansocket-Client"
)

const (
	ReasonRateLimit       = "rate limit"
	ReasonBatchTooLarge   = "batch too large"
	ReasonInvalidJSON     = "invalid json"
	ReasonUnknownType     = "unknown message type"
	ReasonAuthRequired    = "auth required"
	ReasonNotLoggedIn     = "not logged in"
	ReasonAccountChanged  = "account changed"
	ReasonIdentityTimeout = "identity timeout"
	ReasonPongTimeout     = "pong timeout"
	ReasonUnauthedFlood   = "unauthed event flood"
	ReasonReidentifyIdle  = "reidentify ignored"
	ReasonLoggedOutFlood  = "telemetry while logged out"
	ReasonProtocolPrefix  = "protocol_version_mismatch"
)

const (
	AuthFailAuthExpected  = "auth expected"
	AuthFailInvalidGrant  = "invalid-grant"
	AuthFailProofExpected = "proof expected"
	AuthFailInvalidProof  = "invalid-proof"
)
