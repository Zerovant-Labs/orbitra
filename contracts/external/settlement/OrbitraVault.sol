// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

interface ICctpTransmitter {
    function receiveMessage(bytes calldata message, bytes calldata attestation) external returns (bool);
}

interface IReferenceDeposit {
    function token() external view returns (address);
    function vault() external view returns (address);
    function deposit(bytes32 digest, address beneficiary, uint256 net) external;
    function credits(bytes32 digest) external view returns (address beneficiary, uint256 net, bool withdrawn);
}

contract OrbitraVault {
    error Orbitra(uint16 code);

    uint16 private constant ERR_AUTH = 1;
    uint16 private constant ERR_VERSION = 2;
    uint16 private constant ERR_EXPIRED = 4;
    uint16 private constant ERR_ROUTE = 5;
    uint16 private constant ERR_AMOUNT = 6;
    uint16 private constant ERR_REPLAY = 9;
    uint16 private constant ERR_RECIPIENT = 10;
    uint16 private constant ERR_FEE = 11;
    uint16 private constant ERR_EVIDENCE = 12;
    uint16 private constant ERR_STATE = 13;
    uint16 private constant ERR_PROVIDER = 14;
    uint16 private constant ERR_CAPACITY = 15;

    uint32 public constant CCTP_WIRE_VERSION = 1;
    uint32 public constant STELLAR_DOMAIN = 27;
    uint32 public constant SEPOLIA_DOMAIN = 0;
    uint32 public constant MIN_FINALITY_THRESHOLD = 2000;
    uint256 public constant RECOVERY_DELAY = 86400;

    uint256 private constant HEADER_LEN = 148;
    uint256 private constant BODY_FIXED_LEN = 228;
    uint256 private constant ORB1_HOOK_LEN = 92;
    uint256 private constant EXPECTED_MESSAGE_LEN = HEADER_LEN + BODY_FIXED_LEN + ORB1_HOOK_LEN;
    bytes4 private constant ORB1_MAGIC = 0x4f524231;

    uint8 private constant STATE_ABSENT = 0;
    uint8 private constant STATE_FUNDED = 1;
    uint8 private constant STATE_RECOVERABLE = 2;
    uint8 private constant STATE_SPENT = 3;
    uint8 private constant STATE_RECLAIMED = 4;

    event Funded(bytes32 indexed digest, address indexed beneficiary, uint256 net);
    event Applied(bytes32 indexed digest, uint32 attempt, uint256 net);
    event Reclaimed(bytes32 indexed digest, address indexed beneficiary, uint256 net);
    event Rejected(bytes32 indexed digest, uint32 attempt, uint16 code);

    struct Claim {
        address beneficiary;
        address token;
        uint256 net;
        uint64 fundedAt;
        uint32 lastAttempt;
        uint8 state;
    }

    address public immutable transmitter;
    address public immutable token;
    bytes32 public immutable sourceMessenger;
    bytes32 public immutable sourceTreasury;
    bytes32 public immutable sourceToken;
    address public immutable referenceDeposit;

    mapping(bytes32 => Claim) private _claims;
    mapping(bytes32 => bool) public usedNonce;
    mapping(bytes32 => bool) public usedDigest;
    uint256 private _locked = 1;

    modifier nonReentrant() {
        if (_locked != 1) revert Orbitra(ERR_STATE);
        _locked = 2;
        _;
        _locked = 1;
    }

    constructor(
        address transmitter_,
        address token_,
        bytes32 sourceMessenger_,
        bytes32 sourceTreasury_,
        bytes32 sourceToken_,
        address referenceDeposit_
    ) {
        if (transmitter_ == address(0) || token_ == address(0) || referenceDeposit_ == address(0)) {
            revert Orbitra(ERR_RECIPIENT);
        }
        if (sourceMessenger_ == bytes32(0) || sourceTreasury_ == bytes32(0) || sourceToken_ == bytes32(0)) {
            revert Orbitra(ERR_EVIDENCE);
        }
        if (transmitter_.code.length == 0 || token_.code.length == 0 || referenceDeposit_.code.length == 0) {
            revert Orbitra(ERR_RECIPIENT);
        }
        if (
            IReferenceDeposit(referenceDeposit_).vault() != address(this)
                || IReferenceDeposit(referenceDeposit_).token() != token_
        ) {
            revert Orbitra(ERR_RECIPIENT);
        }

        transmitter = transmitter_;
        token = token_;
        sourceMessenger = sourceMessenger_;
        sourceTreasury = sourceTreasury_;
        sourceToken = sourceToken_;
        referenceDeposit = referenceDeposit_;
    }

    function claims(bytes32 digest)
        external
        view
        returns (address beneficiary, address claimToken, uint256 net, uint64 fundedAt, uint32 lastAttempt, uint8 state)
    {
        Claim storage c = _claims[digest];
        beneficiary = c.beneficiary;
        claimToken = c.token;
        net = c.net;
        fundedAt = c.fundedAt;
        lastAttempt = c.lastAttempt;
        state = _effectiveState(c);
    }

    function receiveCctp(bytes calldata message, bytes calldata attestation) external nonReentrant {
        if (attestation.length == 0 || message.length != EXPECTED_MESSAGE_LEN) {
            revert Orbitra(ERR_EVIDENCE);
        }
        if (block.timestamp > type(uint64).max) {
            revert Orbitra(ERR_STATE);
        }

        (bytes32 nonce, uint256 expectedNet) = _validateHeaderAndBody(message);
        (bytes32 digest, address beneficiary, uint256 minimum) = _validateHook(message, expectedNet);

        usedNonce[nonce] = true;
        usedDigest[digest] = true;

        uint256 delta = _receiveAndVerifyDelta(message, attestation, expectedNet, minimum);

        _claims[digest] = Claim({
            beneficiary: beneficiary,
            token: token,
            net: delta,
            fundedAt: uint64(block.timestamp),
            lastAttempt: 0,
            state: STATE_FUNDED
        });

        emit Funded(digest, beneficiary, delta);
    }

    function _validateHeaderAndBody(bytes calldata message) private view returns (bytes32 nonce, uint256 expectedNet) {
        bytes32 selfBytes32 = bytes32(uint256(uint160(address(this))));

        // CCTP V2 Header (offsets 0..148)
        if (uint32(bytes4(message[0:4])) != CCTP_WIRE_VERSION) {
            revert Orbitra(ERR_VERSION);
        }
        if (uint32(bytes4(message[4:8])) != STELLAR_DOMAIN || uint32(bytes4(message[8:12])) != SEPOLIA_DOMAIN) {
            revert Orbitra(ERR_ROUTE);
        }
        nonce = bytes32(message[12:44]);
        if (usedNonce[nonce]) {
            revert Orbitra(ERR_REPLAY);
        }
        if (bytes32(message[44:76]) != sourceMessenger) {
            revert Orbitra(ERR_EVIDENCE);
        }
        if (bytes32(message[76:108]) == bytes32(0)) {
            revert Orbitra(ERR_RECIPIENT);
        }
        if (bytes32(message[108:140]) != selfBytes32) {
            revert Orbitra(ERR_RECIPIENT);
        }
        if (uint32(bytes4(message[144:148])) < MIN_FINALITY_THRESHOLD) {
            revert Orbitra(ERR_EVIDENCE);
        }

        // BurnMessageV2 Body (offsets 148..376)
        if (uint32(bytes4(message[148:152])) != CCTP_WIRE_VERSION) {
            revert Orbitra(ERR_VERSION);
        }
        if (bytes32(message[152:184]) != sourceToken) {
            revert Orbitra(ERR_EVIDENCE);
        }
        if (bytes32(message[184:216]) != selfBytes32) {
            revert Orbitra(ERR_RECIPIENT);
        }

        uint256 amount = uint256(bytes32(message[216:248]));
        if (amount == 0) {
            revert Orbitra(ERR_AMOUNT);
        }
        if (bytes32(message[248:280]) != sourceTreasury) {
            revert Orbitra(ERR_EVIDENCE);
        }

        uint256 maxFee = uint256(bytes32(message[280:312]));
        uint256 feeExecuted = uint256(bytes32(message[312:344]));
        if (feeExecuted > maxFee) {
            revert Orbitra(ERR_FEE);
        }
        if (feeExecuted >= amount) {
            revert Orbitra(ERR_AMOUNT);
        }

        uint256 expirationBlock = uint256(bytes32(message[344:376]));
        if (expirationBlock != 0 && block.number > expirationBlock) {
            revert Orbitra(ERR_EXPIRED);
        }

        expectedNet = amount - feeExecuted;
    }

    function _validateHook(bytes calldata message, uint256 expectedNet)
        private
        view
        returns (bytes32 digest, address beneficiary, uint256 minimum)
    {
        // ORB1 Hook (offsets 376..468, exact 92 bytes)
        if (bytes4(message[376:380]) != ORB1_MAGIC) {
            revert Orbitra(ERR_EVIDENCE);
        }
        digest = bytes32(message[380:412]);
        if (digest == bytes32(0)) {
            revert Orbitra(ERR_EVIDENCE);
        }
        if (usedDigest[digest] || _claims[digest].state != STATE_ABSENT) {
            revert Orbitra(ERR_REPLAY);
        }

        beneficiary = address(bytes20(message[412:432]));
        if (beneficiary == address(0)) {
            revert Orbitra(ERR_RECIPIENT);
        }
        if (address(bytes20(message[432:452])) != referenceDeposit) {
            revert Orbitra(ERR_RECIPIENT);
        }

        minimum = uint256(uint128(bytes16(message[452:468])));
        if (minimum == 0 || expectedNet < minimum) {
            revert Orbitra(ERR_AMOUNT);
        }
    }

    function _receiveAndVerifyDelta(
        bytes calldata message,
        bytes calldata attestation,
        uint256 expectedNet,
        uint256 minimum
    ) private returns (uint256 delta) {
        uint256 beforeBal = _balanceOf(token, address(this));
        bool ok = ICctpTransmitter(transmitter).receiveMessage(message, attestation);
        if (!ok) {
            revert Orbitra(ERR_PROVIDER);
        }
        uint256 afterBal = _balanceOf(token, address(this));
        if (afterBal <= beforeBal) {
            revert Orbitra(ERR_AMOUNT);
        }
        delta = afterBal - beforeBal;
        if (delta != expectedNet || delta < minimum) {
            revert Orbitra(ERR_AMOUNT);
        }
    }

    function execute(bytes32 digest, uint32 attempt) external nonReentrant {
        Claim storage c = _claims[digest];
        if (c.state != STATE_FUNDED && c.state != STATE_RECOVERABLE) {
            revert Orbitra(ERR_STATE);
        }
        if (msg.sender != c.beneficiary) {
            revert Orbitra(ERR_AUTH);
        }
        if (attempt == 0 || attempt != c.lastAttempt + 1) {
            revert Orbitra(ERR_STATE);
        }

        c.lastAttempt = attempt;
        uint256 net = c.net;
        address beneficiary = c.beneficiary;

        uint256 balBefore = _balanceOf(token, address(this));
        _safeApprove(token, referenceDeposit, net);

        try IReferenceDeposit(referenceDeposit).deposit(digest, beneficiary, net) {
            if (_allowance(token, address(this), referenceDeposit) != 0) {
                revert Orbitra(ERR_AMOUNT);
            }
            uint256 balAfter = _balanceOf(token, address(this));
            if (balBefore < balAfter || balBefore - balAfter != net) {
                revert Orbitra(ERR_AMOUNT);
            }
            (address creditedBeneficiary, uint256 creditedNet, bool withdrawn) =
                IReferenceDeposit(referenceDeposit).credits(digest);
            if (creditedBeneficiary != beneficiary || creditedNet != net || withdrawn) {
                revert Orbitra(ERR_EVIDENCE);
            }

            c.state = STATE_SPENT;
            emit Applied(digest, attempt, net);
        } catch (bytes memory errData) {
            if (
                errData.length == 36
                    && keccak256(errData) == keccak256(abi.encodeWithSelector(Orbitra.selector, ERR_CAPACITY))
            ) {
                _safeApprove(token, referenceDeposit, 0);
                uint256 balAfter = _balanceOf(token, address(this));
                if (balAfter != balBefore) {
                    revert Orbitra(ERR_AMOUNT);
                }
                c.state = STATE_RECOVERABLE;
                emit Rejected(digest, attempt, ERR_CAPACITY);
            } else {
                assembly {
                    revert(add(errData, 32), mload(errData))
                }
            }
        }
    }

    function reclaim(bytes32 digest) external nonReentrant {
        Claim storage c = _claims[digest];
        if (c.state == STATE_ABSENT) {
            revert Orbitra(ERR_STATE);
        }
        if (msg.sender != c.beneficiary) {
            revert Orbitra(ERR_AUTH);
        }
        if (_effectiveState(c) != STATE_RECOVERABLE) {
            revert Orbitra(ERR_STATE);
        }

        uint256 net = c.net;
        address beneficiary = c.beneficiary;
        c.state = STATE_RECLAIMED;

        uint256 balBefore = _balanceOf(token, beneficiary);
        _safeTransfer(token, beneficiary, net);
        uint256 balAfter = _balanceOf(token, beneficiary);
        if (balAfter < balBefore || balAfter - balBefore != net) {
            revert Orbitra(ERR_AMOUNT);
        }

        emit Reclaimed(digest, beneficiary, net);
    }

    function _effectiveState(Claim storage c) private view returns (uint8) {
        if (c.state == STATE_FUNDED && block.timestamp >= uint256(c.fundedAt) + RECOVERY_DELAY) {
            return STATE_RECOVERABLE;
        }
        return c.state;
    }

    function _balanceOf(address erc20, address account) private view returns (uint256 bal) {
        if (erc20.code.length == 0) revert Orbitra(ERR_PROVIDER);
        (bool ok, bytes memory data) = erc20.staticcall(abi.encodeWithSignature("balanceOf(address)", account));
        if (!ok || data.length < 32) revert Orbitra(ERR_PROVIDER);
        bal = abi.decode(data, (uint256));
    }

    function _allowance(address erc20, address owner, address spender) private view returns (uint256 allowed) {
        if (erc20.code.length == 0) revert Orbitra(ERR_PROVIDER);
        (bool ok, bytes memory data) =
            erc20.staticcall(abi.encodeWithSignature("allowance(address,address)", owner, spender));
        if (!ok || data.length < 32) revert Orbitra(ERR_PROVIDER);
        allowed = abi.decode(data, (uint256));
    }

    function _safeTransfer(address erc20, address to, uint256 amount) private {
        if (erc20.code.length == 0) revert Orbitra(ERR_PROVIDER);
        (bool ok, bytes memory data) = erc20.call(abi.encodeWithSignature("transfer(address,uint256)", to, amount));
        if (!ok || (data.length != 0 && (data.length < 32 || !abi.decode(data, (bool))))) {
            revert Orbitra(ERR_AMOUNT);
        }
    }

    function _safeApprove(address erc20, address spender, uint256 amount) private {
        if (erc20.code.length == 0) revert Orbitra(ERR_PROVIDER);
        if (amount != 0 && _allowance(erc20, address(this), spender) != 0) {
            (bool okZero, bytes memory dataZero) =
                erc20.call(abi.encodeWithSignature("approve(address,uint256)", spender, 0));
            if (!okZero || (dataZero.length != 0 && (dataZero.length < 32 || !abi.decode(dataZero, (bool))))) {
                revert Orbitra(ERR_PROVIDER);
            }
        }
        (bool ok, bytes memory data) = erc20.call(abi.encodeWithSignature("approve(address,uint256)", spender, amount));
        if (!ok || (data.length != 0 && (data.length < 32 || !abi.decode(data, (bool))))) {
            revert Orbitra(ERR_PROVIDER);
        }
    }
}
