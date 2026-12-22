// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

contract OrbitraTestOFT {
    struct Origin {
        uint32 srcEid;
        bytes32 sender;
        uint64 nonce;
    }

    string public constant name = "Orbitra Test OFT";
    string public constant symbol = "ORBLZ";
    uint8 public constant decimals = 6;

    uint32 public constant LOCAL_EID = 40161;
    uint32 public constant STELLAR_EID = 40600;
    address public constant SEPOLIA_ENDPOINT = 0x6EDCE65403992e310A62460808c4b910D972f10f;

    address public immutable endpoint;
    address public delegate;
    bytes32 public peerStellar;
    uint64 public lastNonce;

    mapping(bytes32 => bool) public processedGuids;
    mapping(uint32 => mapping(bytes32 => mapping(uint64 => bool))) public processedNonces;

    uint256 public totalSupply;
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;

    error Unavailable();
    error InvalidEndpoint();
    error InvalidDelegate();
    error UnauthorizedDelegate();
    error InvalidSrcEid();
    error InvalidPeer();
    error PeerAlreadySet();
    error InvalidNonce();
    error ReplayDetected();
    error ArbitraryDataForbidden();
    error InvalidRecipient();
    error InvalidSpender();
    error ZeroAmount();
    error InsufficientBalance();
    error InsufficientAllowance();
    error NativeValueForbidden();

    event Transfer(address indexed from, address indexed to, uint256 value);
    event Approval(address indexed owner, address indexed spender, uint256 value);
    event PeerSet(uint32 indexed eid, bytes32 indexed peer);
    event OFTReceived(
        bytes32 indexed guid,
        uint32 srcEid,
        address indexed toAddress,
        uint256 amountSentLD,
        uint256 amountReceivedLD
    );

    constructor(address _endpoint, address _delegate) {
        if (_endpoint == address(0)) revert InvalidEndpoint();
        if (_delegate == address(0)) revert InvalidDelegate();
        endpoint = _endpoint;
        delegate = _delegate;
        if (_endpoint.code.length > 0) {
            (bool ok, ) = _endpoint.call(
                abi.encodeWithSignature("setDelegate(address)", _delegate)
            );
            if (!ok) revert InvalidEndpoint();
        } else if (_endpoint != SEPOLIA_ENDPOINT) {
            // An endpoint without code could be a key holder able to mint without backing.
            revert InvalidEndpoint();
        }
    }

    function foundationStatus() external pure {
        revert Unavailable();
    }

    function oAppVersion() external pure returns (uint64 senderVersion, uint64 receiverVersion) {
        return (1, 1);
    }

    function peers(uint32 _eid) external view returns (bytes32) {
        return _eid == STELLAR_EID ? peerStellar : bytes32(0);
    }

    function allowInitializePath(Origin calldata _origin) external view returns (bool) {
        return
            _origin.srcEid == STELLAR_EID &&
            peerStellar != bytes32(0) &&
            _origin.sender == peerStellar;
    }

    function nextNonce(uint32, bytes32) external pure returns (uint64) {
        return 0;
    }

    function setPeer(bytes32 _peerStellar) external {
        if (msg.sender != delegate) revert UnauthorizedDelegate();
        if (_peerStellar == bytes32(0)) revert InvalidPeer();
        if (peerStellar != bytes32(0)) revert PeerAlreadySet();
        peerStellar = _peerStellar;
        emit PeerSet(STELLAR_EID, _peerStellar);
    }

    function lzReceive(
        Origin calldata _origin,
        bytes32 _guid,
        bytes calldata _message,
        address,
        bytes calldata
    ) external payable {
        if (msg.sender != endpoint) revert InvalidEndpoint();
        // Orbitra options request zero value and nothing here can pay native funds out.
        if (msg.value != 0) revert NativeValueForbidden();
        if (_origin.srcEid != STELLAR_EID) revert InvalidSrcEid();
        if (peerStellar == bytes32(0) || _origin.sender != peerStellar) revert InvalidPeer();
        if (
            _origin.nonce == 0
                || processedNonces[_origin.srcEid][_origin.sender][_origin.nonce]
        ) revert InvalidNonce();
        if (_guid == bytes32(0) || processedGuids[_guid]) revert ReplayDetected();

        (address recipient, uint256 amount) = _decodeMessage(_message);

        processedNonces[_origin.srcEid][_origin.sender][_origin.nonce] = true;
        if (_origin.nonce > lastNonce) {
            lastNonce = _origin.nonce;
        }
        processedGuids[_guid] = true;

        _mint(recipient, amount);
        emit OFTReceived(_guid, _origin.srcEid, recipient, amount, amount);
    }

    function transfer(address to, uint256 value) external returns (bool) {
        _transfer(msg.sender, to, value);
        return true;
    }

    function approve(address spender, uint256 value) external returns (bool) {
        if (spender == address(0)) revert InvalidSpender();
        allowance[msg.sender][spender] = value;
        emit Approval(msg.sender, spender, value);
        return true;
    }

    function transferFrom(address from, address to, uint256 value) external returns (bool) {
        uint256 currentAllowance = allowance[from][msg.sender];
        if (currentAllowance != type(uint256).max) {
            if (currentAllowance < value) revert InsufficientAllowance();
            unchecked {
                allowance[from][msg.sender] = currentAllowance - value;
            }
        }
        _transfer(from, to, value);
        return true;
    }

    function _decodeMessage(
        bytes calldata message
    ) internal pure returns (address recipient, uint256 amount) {
        if (message.length != 40) revert ArbitraryDataForbidden();

        uint256 recipientWord = uint256(bytes32(message[0:32]));
        if (recipientWord >> 160 != 0) revert InvalidRecipient();

        recipient = address(uint160(recipientWord));
        if (recipient == address(0)) revert InvalidRecipient();

        uint64 amountSd = uint64(bytes8(message[32:40]));
        if (amountSd == 0) revert ZeroAmount();

        amount = uint256(amountSd);
    }

    function _transfer(address from, address to, uint256 value) internal {
        if (to == address(0)) revert InvalidRecipient();
        uint256 fromBalance = balanceOf[from];
        if (fromBalance < value) revert InsufficientBalance();
        unchecked {
            balanceOf[from] = fromBalance - value;
            balanceOf[to] += value;
        }
        emit Transfer(from, to, value);
    }

    function _mint(address to, uint256 amount) internal {
        totalSupply += amount;
        unchecked {
            balanceOf[to] += amount;
        }
        emit Transfer(address(0), to, amount);
    }
}