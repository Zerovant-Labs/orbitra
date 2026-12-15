// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {OrbitraVault} from "../../contracts/external/settlement/OrbitraVault.sol";
import {ReferenceDeposit} from "../../contracts/external/settlement/ReferenceDeposit.sol";

interface Vm {
    function warp(uint256 newTimestamp) external;
    function roll(uint256 newHeight) external;
    function prank(address msgSender) external;
    function expectRevert(bytes calldata revertData) external;
    function expectEmit(bool checkTopic1, bool checkTopic2, bool checkTopic3, bool checkData) external;
    function computeCreateAddress(address deployer, uint256 nonce) external pure returns (address);
    function getNonce(address account) external view returns (uint64);
}

contract MockUSDC {
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;

    bool public shortMint;
    bool public shortTransfer;

    function mint(address to, uint256 amount) external {
        balanceOf[to] += amount;
    }

    function setShortMint(bool v) external {
        shortMint = v;
    }

    function setShortTransfer(bool v) external {
        shortTransfer = v;
    }

    function approve(address spender, uint256 amount) external returns (bool) {
        allowance[msg.sender][spender] = amount;
        return true;
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        uint256 delivered = shortTransfer && amount > 1 ? amount - 1 : amount;
        require(balanceOf[msg.sender] >= amount, "bal");
        balanceOf[msg.sender] -= amount;
        balanceOf[to] += delivered;
        return true;
    }

    function transferFrom(address from, address to, uint256 amount) external returns (bool) {
        uint256 allowed = allowance[from][msg.sender];
        require(allowed >= amount, "allow");
        allowance[from][msg.sender] = allowed - amount;
        uint256 delivered = shortTransfer && amount > 1 ? amount - 1 : amount;
        require(balanceOf[from] >= amount, "bal");
        balanceOf[from] -= amount;
        balanceOf[to] += delivered;
        return true;
    }

    function mintDelta(address to, uint256 amount) external {
        uint256 minted = shortMint && amount > 1 ? amount - 1 : amount;
        balanceOf[to] += minted;
    }
}

contract MockTransmitter {
    MockUSDC public immutable usdc;
    bool public returnValue = true;
    bool public reenterVault;

    constructor(MockUSDC usdc_) {
        usdc = usdc_;
    }

    function setReturnValue(bool v) external {
        returnValue = v;
    }

    function setReenterVault(bool v) external {
        reenterVault = v;
    }

    function receiveMessage(bytes calldata message, bytes calldata attestation) external returns (bool) {
        if (!returnValue) {
            return false;
        }
        address mintRecipient = address(uint160(uint256(bytes32(message[184:216]))));
        uint256 amount = uint256(bytes32(message[216:248]));
        uint256 feeExecuted = uint256(bytes32(message[312:344]));
        usdc.mintDelta(mintRecipient, amount - feeExecuted);

        if (reenterVault) {
            reenterVault = false;
            OrbitraVault(msg.sender).receiveCctp(message, attestation);
        }
        return true;
    }
}

contract ReentrantDepositStub {
    address public token;
    address public vault;

    constructor(address token_, address vault_) {
        token = token_;
        vault = vault_;
    }

    function deposit(bytes32 digest, address, uint256) external {
        OrbitraVault(vault).reclaim(digest);
    }

    function credits(bytes32) external pure returns (address, uint256, bool) {
        return (address(0), 0, false);
    }
}

contract VaultAndReferenceDepositTest {
    Vm private constant VM = Vm(0x7109709ECfa91a80626fF3989D68f67F5b1DD12D);

    bytes32 private constant SRC_MESSENGER = bytes32(uint256(0x1111));
    bytes32 private constant SRC_TREASURY = bytes32(uint256(0x2222));
    bytes32 private constant SRC_TOKEN = bytes32(uint256(0x3333));
    bytes32 private constant DST_MESSENGER = bytes32(uint256(uint160(0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA)));
    address private constant BENEFICIARY = address(0x1212121212121212121212121212121212121212);
    address private constant OTHER = address(0x9999999999999999999999999999999999999999);
    uint256 private constant REF_CAPACITY = 1_500_000;

    event Funded(bytes32 indexed digest, address indexed beneficiary, uint256 net);
    event Applied(bytes32 indexed digest, uint32 attempt, uint256 net);
    event Reclaimed(bytes32 indexed digest, address indexed beneficiary, uint256 net);
    event Rejected(bytes32 indexed digest, uint32 attempt, uint16 code);
    event Deposited(bytes32 indexed digest, address indexed beneficiary, uint256 net);
    event Withdrawn(bytes32 indexed digest, uint256 net);

    MockUSDC private usdc;
    MockTransmitter private transmitter;
    ReferenceDeposit private refDeposit;
    OrbitraVault private vault;

    struct CctpParams {
        uint32 headerVersion;
        uint32 srcDomain;
        uint32 dstDomain;
        bytes32 nonce;
        bytes32 sender;
        bytes32 headerRecipient;
        bytes32 destinationCaller;
        uint32 minFinality;
        uint32 executedFinality;
        uint32 bodyVersion;
        bytes32 burnToken;
        bytes32 mintRecipient;
        uint256 amount;
        bytes32 messageSender;
        uint256 maxFee;
        uint256 feeExecuted;
        uint256 expirationBlock;
        bytes4 magic;
        bytes32 digest;
        address beneficiary;
        address refAddr;
        uint128 minimum;
    }

    function setUp() public {
        usdc = new MockUSDC();
        transmitter = new MockTransmitter(usdc);

        uint64 nonce = VM.getNonce(address(this));
        address predictedVault = VM.computeCreateAddress(address(this), nonce + 1);
        refDeposit = new ReferenceDeposit(address(usdc), predictedVault, REF_CAPACITY);
        vault = new OrbitraVault(
            address(transmitter), address(usdc), SRC_MESSENGER, SRC_TREASURY, SRC_TOKEN, address(refDeposit)
        );
        require(address(vault) == predictedVault, "predicted vault mismatch");
    }

    function _defaultParams(bytes32 nonce, bytes32 digest, uint256 amount, uint256 fee, uint128 minimum)
        private
        view
        returns (CctpParams memory p)
    {
        bytes32 vaultBytes32 = bytes32(uint256(uint160(address(vault))));
        p = CctpParams({
            headerVersion: 1,
            srcDomain: 27,
            dstDomain: 0,
            nonce: nonce,
            sender: SRC_MESSENGER,
            headerRecipient: DST_MESSENGER,
            destinationCaller: vaultBytes32,
            minFinality: 2000,
            executedFinality: 2000,
            bodyVersion: 1,
            burnToken: SRC_TOKEN,
            mintRecipient: vaultBytes32,
            amount: amount,
            messageSender: SRC_TREASURY,
            maxFee: fee + 1_000,
            feeExecuted: fee,
            expirationBlock: 0,
            magic: 0x4f524231,
            digest: digest,
            beneficiary: BENEFICIARY,
            refAddr: address(refDeposit),
            minimum: minimum
        });
    }

    function _encodeMessage(CctpParams memory p) private pure returns (bytes memory) {
        bytes memory header = abi.encodePacked(
            p.headerVersion,
            p.srcDomain,
            p.dstDomain,
            p.nonce,
            p.sender,
            p.headerRecipient,
            p.destinationCaller,
            p.minFinality,
            p.executedFinality
        );
        bytes memory body = abi.encodePacked(
            p.bodyVersion,
            p.burnToken,
            p.mintRecipient,
            p.amount,
            p.messageSender,
            p.maxFee,
            p.feeExecuted,
            p.expirationBlock
        );
        bytes memory hook = abi.encodePacked(p.magic, p.digest, p.beneficiary, p.refAddr, p.minimum);
        require(header.length == 148 && body.length == 228 && hook.length == 92, "bad fixture len");
        return abi.encodePacked(header, body, hook);
    }

    function testImmutablesAndDeploymentBinding() external view {
        require(vault.transmitter() == address(transmitter));
        require(vault.token() == address(usdc));
        require(vault.sourceMessenger() == SRC_MESSENGER);
        require(vault.sourceTreasury() == SRC_TREASURY);
        require(vault.sourceToken() == SRC_TOKEN);
        require(vault.referenceDeposit() == address(refDeposit));
        require(refDeposit.token() == address(usdc));
        require(refDeposit.vault() == address(vault));
        require(refDeposit.capacity() == REF_CAPACITY);
    }

    function testOneUsdcDepositAndWithdraw() external {
        bytes32 nonce = keccak256("nonce-1");
        bytes32 digest = keccak256("digest-1");
        CctpParams memory p = _defaultParams(nonce, digest, 1_000_000, 5_000, 990_000);
        bytes memory msgBytes = _encodeMessage(p);

        VM.warp(1_700_000_000);
        VM.expectEmit(true, true, false, true);
        emit Funded(digest, BENEFICIARY, 995_000);
        vault.receiveCctp(msgBytes, hex"deadbeef");

        (address b, address t, uint256 net, uint64 fundedAt, uint32 lastAttempt, uint8 st) = vault.claims(digest);
        require(b == BENEFICIARY && t == address(usdc) && net == 995_000);
        require(fundedAt == 1_700_000_000 && lastAttempt == 0 && st == 1);
        require(vault.usedNonce(nonce) && vault.usedDigest(digest));

        // Non-beneficiary cannot execute
        VM.prank(OTHER);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(1)));
        vault.execute(digest, 1);

        // Wrong attempt sequence rejected
        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.execute(digest, 2);

        // Execute succeeds and credits ReferenceDeposit
        VM.expectEmit(true, true, false, true);
        emit Deposited(digest, BENEFICIARY, 995_000);
        VM.expectEmit(true, false, false, true);
        emit Applied(digest, 1, 995_000);
        VM.prank(BENEFICIARY);
        vault.execute(digest, 1);

        (,,,, lastAttempt, st) = vault.claims(digest);
        require(lastAttempt == 1 && st == 3);
        require(usdc.allowance(address(vault), address(refDeposit)) == 0);
        require(usdc.balanceOf(address(refDeposit)) == 995_000);

        (address cb, uint256 cnet, bool withdrawn) = refDeposit.credits(digest);
        require(cb == BENEFICIARY && cnet == 995_000 && !withdrawn);

        // Reclaim after spent must revert
        VM.warp(1_700_000_000 + 86400);
        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.reclaim(digest);

        // Non-beneficiary cannot withdraw
        VM.prank(OTHER);
        VM.expectRevert(abi.encodeWithSelector(ReferenceDeposit.Orbitra.selector, uint16(1)));
        refDeposit.withdraw(digest);

        // Beneficiary withdraws once
        VM.expectEmit(true, false, false, true);
        emit Withdrawn(digest, 995_000);
        VM.prank(BENEFICIARY);
        refDeposit.withdraw(digest);
        require(usdc.balanceOf(BENEFICIARY) == 995_000);
        (,, withdrawn) = refDeposit.credits(digest);
        require(withdrawn);

        // Replay withdraw fails
        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(ReferenceDeposit.Orbitra.selector, uint16(9)));
        refDeposit.withdraw(digest);
    }

    function testTwoUsdcOverCapacityRejectedThenReclaimed() external {
        bytes32 nonce = keccak256("nonce-2");
        bytes32 digest = keccak256("digest-2");
        CctpParams memory p = _defaultParams(nonce, digest, 2_000_000, 10_000, 1_990_000);

        VM.warp(1_700_000_000);
        vault.receiveCctp(_encodeMessage(p), hex"cafebabe");

        // Before failure or 24h timeout, reclaim reverts
        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.reclaim(digest);

        // Attempt 1 catches Orbitra(15), zeroes allowance, retains full 1_990_000, persists state 2
        VM.expectEmit(true, false, false, true);
        emit Rejected(digest, 1, 15);
        VM.prank(BENEFICIARY);
        vault.execute(digest, 1);

        (address b,, uint256 net,, uint32 lastAttempt, uint8 st) = vault.claims(digest);
        require(b == BENEFICIARY && net == 1_990_000 && lastAttempt == 1 && st == 2);
        require(usdc.allowance(address(vault), address(refDeposit)) == 0);
        require(usdc.balanceOf(address(vault)) == 1_990_000);

        // Retry attempt 2 also rejected with Orbitra(15)
        VM.expectEmit(true, false, false, true);
        emit Rejected(digest, 2, 15);
        VM.prank(BENEFICIARY);
        vault.execute(digest, 2);

        (,,,, lastAttempt, st) = vault.claims(digest);
        require(lastAttempt == 2 && st == 2);

        // Reclaim pays exact full principal to beneficiary and prevents later execute
        VM.expectEmit(true, true, false, true);
        emit Reclaimed(digest, BENEFICIARY, 1_990_000);
        VM.prank(BENEFICIARY);
        vault.reclaim(digest);
        require(usdc.balanceOf(BENEFICIARY) == 1_990_000);
        require(usdc.balanceOf(address(vault)) == 0);
        (,,,,, st) = vault.claims(digest);
        require(st == 4);

        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.execute(digest, 3);
    }

    function testTimeoutEffectiveStateAndCompetingReclaimVsExecute() external {
        bytes32 digest = keccak256("digest-timeout");
        CctpParams memory p = _defaultParams(keccak256("nonce-timeout"), digest, 1_000_000, 5_000, 990_000);

        VM.warp(1_700_000_000);
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // At +86399s: stored and effective state is still 1 (Funded)
        VM.warp(1_700_000_000 + 86399);
        (,,,,, uint8 stBefore) = vault.claims(digest);
        require(stBefore == 1);
        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.reclaim(digest);

        // At +86400s: getter exposes effective state 2 (Recoverable) without extra tx
        VM.warp(1_700_000_000 + 86400);
        (,,,,, uint8 stAt) = vault.claims(digest);
        require(stAt == 2);

        // Reclaim wins -> subsequent execute fails
        VM.prank(BENEFICIARY);
        vault.reclaim(digest);
        require(usdc.balanceOf(BENEFICIARY) == 995_000);

        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.execute(digest, 1);

        // Second claim at +86400s: execute wins -> subsequent reclaim fails
        bytes32 digest2 = keccak256("digest-timeout-2");
        CctpParams memory p2 = _defaultParams(keccak256("nonce-timeout-2"), digest2, 1_000_000, 5_000, 990_000);
        VM.warp(1_700_100_000);
        vault.receiveCctp(_encodeMessage(p2), hex"02");
        VM.warp(1_700_100_000 + 86400);
        VM.prank(BENEFICIARY);
        vault.execute(digest2, 1);

        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.reclaim(digest2);
    }

    function testT008MalformedProofAndMismatchedCreditRollback() external {
        // 1. Bad header version
        CctpParams memory p = _defaultParams(keccak256("n-bad-ver"), keccak256("d-bad-ver"), 1_000_000, 0, 990_000);
        p.headerVersion = 2;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(2)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 2. Bad source/dest domains
        p = _defaultParams(keccak256("n-bad-dom"), keccak256("d-bad-dom"), 1_000_000, 0, 990_000);
        p.srcDomain = 28;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(5)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        p = _defaultParams(keccak256("n-bad-dst"), keccak256("d-bad-dst"), 1_000_000, 0, 990_000);
        p.dstDomain = 1;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(5)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 3. Bad sender (sourceMessenger)
        p = _defaultParams(keccak256("n-bad-snd"), keccak256("d-bad-snd"), 1_000_000, 0, 990_000);
        p.sender = bytes32(uint256(0x9999));
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(12)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 4. Bad destinationCaller
        p = _defaultParams(keccak256("n-bad-cal"), keccak256("d-bad-cal"), 1_000_000, 0, 990_000);
        p.destinationCaller = bytes32(uint256(uint160(OTHER)));
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(10)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 5. Low executed finality (< 2000)
        p = _defaultParams(keccak256("n-bad-fin"), keccak256("d-bad-fin"), 1_000_000, 0, 990_000);
        p.executedFinality = 1000;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(12)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 6. Bad body version
        p = _defaultParams(keccak256("n-bad-bv"), keccak256("d-bad-bv"), 1_000_000, 0, 990_000);
        p.bodyVersion = 2;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(2)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 7. Bad burnToken and bad messageSender and bad mintRecipient
        p = _defaultParams(keccak256("n-bad-tok"), keccak256("d-bad-tok"), 1_000_000, 0, 990_000);
        p.burnToken = bytes32(uint256(0x8888));
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(12)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        p = _defaultParams(keccak256("n-bad-trs"), keccak256("d-bad-trs"), 1_000_000, 0, 990_000);
        p.messageSender = bytes32(uint256(0x7777));
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(12)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        p = _defaultParams(keccak256("n-bad-mnt"), keccak256("d-bad-mnt"), 1_000_000, 0, 990_000);
        p.mintRecipient = bytes32(uint256(uint160(OTHER)));
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(10)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 8. Fee > maxFee, net < minimum, expired block
        p = _defaultParams(keccak256("n-bad-fee"), keccak256("d-bad-fee"), 1_000_000, 10_000, 990_000);
        p.maxFee = 5_000;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(11)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        p = _defaultParams(keccak256("n-bad-min"), keccak256("d-bad-min"), 1_000_000, 20_000, 990_000);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(6)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        VM.roll(500);
        p = _defaultParams(keccak256("n-bad-exp"), keccak256("d-bad-exp"), 1_000_000, 0, 990_000);
        p.expirationBlock = 499;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(4)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 9. Bad hook magic, trailing byte, zero digest, zero beneficiary, wrong referenceDeposit
        p = _defaultParams(keccak256("n-bad-mag"), keccak256("d-bad-mag"), 1_000_000, 0, 990_000);
        p.magic = 0x4f524232;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(12)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        p = _defaultParams(keccak256("n-bad-len"), keccak256("d-bad-len"), 1_000_000, 0, 990_000);
        bytes memory withTrailing = abi.encodePacked(_encodeMessage(p), uint8(0));
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(12)));
        vault.receiveCctp(withTrailing, hex"01");

        p = _defaultParams(keccak256("n-bad-dig"), bytes32(0), 1_000_000, 0, 990_000);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(12)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        p = _defaultParams(keccak256("n-bad-ben"), keccak256("d-bad-ben"), 1_000_000, 0, 990_000);
        p.beneficiary = address(0);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(10)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        p = _defaultParams(keccak256("n-bad-ref"), keccak256("d-bad-ref"), 1_000_000, 0, 990_000);
        p.refAddr = OTHER;
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(10)));
        vault.receiveCctp(_encodeMessage(p), hex"01");

        // 10. Short mint delta rolls back atomically (no funded claim, no nonce/digest guard leak)
        bytes32 nShort = keccak256("n-short");
        bytes32 dShort = keccak256("d-short");
        p = _defaultParams(nShort, dShort, 1_000_000, 5_000, 990_000);
        usdc.setShortMint(true);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(6)));
        vault.receiveCctp(_encodeMessage(p), hex"01");
        usdc.setShortMint(false);
        require(!vault.usedNonce(nShort) && !vault.usedDigest(dShort));
        (address cb,,,,, uint8 cs) = vault.claims(dShort);
        require(cb == address(0) && cs == 0);

        // 11. Transmitter failure & reentrancy rollback
        transmitter.setReturnValue(false);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(14)));
        vault.receiveCctp(_encodeMessage(p), hex"01");
        transmitter.setReturnValue(true);

        transmitter.setReenterVault(true);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        vault.receiveCctp(_encodeMessage(p), hex"01");
        transmitter.setReenterVault(false);
        require(!vault.usedNonce(nShort) && !vault.usedDigest(dShort));

        // 12. Valid mint succeeds, replay nonce or digest reverts with Orbitra(9)
        vault.receiveCctp(_encodeMessage(p), hex"01");
        CctpParams memory pReplayDigest = _defaultParams(keccak256("n-other"), dShort, 1_000_000, 5_000, 990_000);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(9)));
        vault.receiveCctp(_encodeMessage(pReplayDigest), hex"01");

        CctpParams memory pReplayNonce = _defaultParams(nShort, keccak256("d-other"), 1_000_000, 5_000, 990_000);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(9)));
        vault.receiveCctp(_encodeMessage(pReplayNonce), hex"01");

        // 13. Non-vault calling ReferenceDeposit.deposit reverts Orbitra(1)
        VM.prank(OTHER);
        VM.expectRevert(abi.encodeWithSelector(ReferenceDeposit.Orbitra.selector, uint16(1)));
        refDeposit.deposit(keccak256("d-direct"), BENEFICIARY, 100);

        // 14. Unexpected error inside ReferenceDeposit (non-capacity) reverts entire execute
        usdc.setShortTransfer(true);
        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(ReferenceDeposit.Orbitra.selector, uint16(6)));
        vault.execute(dShort, 1);
        usdc.setShortTransfer(false);
        // Attempt was NOT consumed on unexpected revert; stored state remains 1
        (,,,, uint32 attemptAfterRevert, uint8 stateAfterRevert) = vault.claims(dShort);
        require(attemptAfterRevert == 0 && stateAfterRevert == 1);
    }

    function testReentrancyOnExecuteBlocked() external {
        uint64 nonce = VM.getNonce(address(this));
        address predictedVault = VM.computeCreateAddress(address(this), nonce + 1);
        ReentrantDepositStub evilRef = new ReentrantDepositStub(address(usdc), predictedVault);
        OrbitraVault v2 = new OrbitraVault(
            address(transmitter), address(usdc), SRC_MESSENGER, SRC_TREASURY, SRC_TOKEN, address(evilRef)
        );
        bytes32 vaultBytes32 = bytes32(uint256(uint160(address(v2))));
        bytes32 d = keccak256("d-reenter");
        CctpParams memory p = _defaultParams(keccak256("n-reenter"), d, 1_000_000, 5_000, 990_000);
        p.destinationCaller = vaultBytes32;
        p.mintRecipient = vaultBytes32;
        p.refAddr = address(evilRef);

        VM.warp(1_700_000_000);
        v2.receiveCctp(_encodeMessage(p), hex"01");
        VM.warp(1_700_000_000 + 86400);

        VM.prank(BENEFICIARY);
        VM.expectRevert(abi.encodeWithSelector(OrbitraVault.Orbitra.selector, uint16(13)));
        v2.execute(d, 1);
    }
}
