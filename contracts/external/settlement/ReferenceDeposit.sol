// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

contract ReferenceDeposit {
    error Orbitra(uint16 code);

    uint16 private constant ERR_AUTH = 1;
    uint16 private constant ERR_AMOUNT = 6;
    uint16 private constant ERR_REPLAY = 9;
    uint16 private constant ERR_RECIPIENT = 10;
    uint16 private constant ERR_EVIDENCE = 12;
    uint16 private constant ERR_STATE = 13;
    uint16 private constant ERR_PROVIDER = 14;
    uint16 private constant ERR_CAPACITY = 15;

    event Deposited(bytes32 indexed digest, address indexed beneficiary, uint256 net);
    event Withdrawn(bytes32 indexed digest, uint256 net);

    struct Credit {
        address beneficiary;
        uint256 net;
        bool withdrawn;
    }

    address public immutable token;
    address public immutable vault;
    uint256 public immutable capacity;

    mapping(bytes32 => Credit) public credits;
    uint256 private _locked = 1;

    modifier nonReentrant() {
        if (_locked != 1) revert Orbitra(ERR_STATE);
        _locked = 2;
        _;
        _locked = 1;
    }

    constructor(address token_, address predictedVault_, uint256 capacity_) {
        if (token_ == address(0) || predictedVault_ == address(0)) {
            revert Orbitra(ERR_RECIPIENT);
        }
        if (capacity_ == 0) {
            revert Orbitra(ERR_AMOUNT);
        }
        token = token_;
        vault = predictedVault_;
        capacity = capacity_;
    }

    function deposit(bytes32 digest, address beneficiary, uint256 net) external nonReentrant {
        if (msg.sender != vault) revert Orbitra(ERR_AUTH);
        if (digest == bytes32(0)) revert Orbitra(ERR_EVIDENCE);
        if (beneficiary == address(0)) revert Orbitra(ERR_RECIPIENT);
        if (net == 0) revert Orbitra(ERR_AMOUNT);
        if (net > capacity) revert Orbitra(ERR_CAPACITY);
        if (credits[digest].beneficiary != address(0)) revert Orbitra(ERR_REPLAY);

        uint256 beforeBal = _balanceOf(token, address(this));
        _safeTransferFrom(token, msg.sender, address(this), net);
        uint256 afterBal = _balanceOf(token, address(this));
        if (afterBal < beforeBal || afterBal - beforeBal != net) {
            revert Orbitra(ERR_AMOUNT);
        }

        credits[digest] = Credit({beneficiary: beneficiary, net: net, withdrawn: false});
        emit Deposited(digest, beneficiary, net);
    }

    function withdraw(bytes32 digest) external nonReentrant {
        Credit storage credit = credits[digest];
        address beneficiary = credit.beneficiary;
        if (beneficiary == address(0)) revert Orbitra(ERR_STATE);
        if (msg.sender != beneficiary) revert Orbitra(ERR_AUTH);
        if (credit.withdrawn) revert Orbitra(ERR_REPLAY);

        uint256 net = credit.net;
        credit.withdrawn = true;

        uint256 beforeBal = _balanceOf(token, beneficiary);
        _safeTransfer(token, beneficiary, net);
        uint256 afterBal = _balanceOf(token, beneficiary);
        if (afterBal < beforeBal || afterBal - beforeBal != net) {
            revert Orbitra(ERR_AMOUNT);
        }

        emit Withdrawn(digest, net);
    }

    function _balanceOf(address erc20, address account) private view returns (uint256 bal) {
        if (erc20.code.length == 0) revert Orbitra(ERR_PROVIDER);
        (bool ok, bytes memory data) = erc20.staticcall(abi.encodeWithSignature("balanceOf(address)", account));
        if (!ok || data.length < 32) revert Orbitra(ERR_PROVIDER);
        bal = abi.decode(data, (uint256));
    }

    function _safeTransfer(address erc20, address to, uint256 amount) private {
        if (erc20.code.length == 0) revert Orbitra(ERR_PROVIDER);
        (bool ok, bytes memory data) = erc20.call(abi.encodeWithSignature("transfer(address,uint256)", to, amount));
        if (!ok || (data.length != 0 && (data.length < 32 || !abi.decode(data, (bool))))) {
            revert Orbitra(ERR_AMOUNT);
        }
    }

    function _safeTransferFrom(address erc20, address from, address to, uint256 amount) private {
        if (erc20.code.length == 0) revert Orbitra(ERR_PROVIDER);
        (bool ok, bytes memory data) =
            erc20.call(abi.encodeWithSignature("transferFrom(address,address,uint256)", from, to, amount));
        if (!ok || (data.length != 0 && (data.length < 32 || !abi.decode(data, (bool))))) {
            revert Orbitra(ERR_AMOUNT);
        }
    }
}
