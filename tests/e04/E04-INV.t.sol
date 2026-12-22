// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {OrbitraTestOFT} from "../../contracts/external/rail-layerzero/OrbitraTestOFT.sol";

interface VmOft {
    function prank(address) external;
    function assume(bool) external pure;
    function deal(address, uint256) external;
    function expectRevert(bytes4) external;
}

VmOft constant VMO = VmOft(0x7109709ECfa91a80626fF3989D68f67F5b1DD12D);
uint32 constant EID = 40600;
bytes32 constant PEER = keccak256("orbitra.stellar.testnet.adapter.v1");

contract EndpointDouble {
    function setDelegate(address) external {}

    function deliver(OrbitraTestOFT oft, uint32 eid, bytes32 sender, uint64 nonce, bytes32 guid, bytes calldata message)
        external
        payable
    {
        oft.lzReceive{value: msg.value}(
            OrbitraTestOFT.Origin({srcEid: eid, sender: sender, nonce: nonce}), guid, message, address(this), ""
        );
    }
}

function payload(address to, uint64 amount) pure returns (bytes memory) {
    return abi.encodePacked(bytes32(uint256(uint160(to))), amount);
}

contract OftFuzzTest {
    EndpointDouble private ep;
    OrbitraTestOFT private oft;
    address private constant ALICE = address(0xA11CE);

    function setUp() public {
        ep = new EndpointDouble();
        oft = new OrbitraTestOFT(address(ep), address(this));
        oft.setPeer(PEER);
    }

    /// Orbitra options always request zero value and the token has no way to pay native funds out.
    function testNativeValueIsRejectedNotTrapped() external {
        VMO.deal(address(this), 1 ether);
        VMO.expectRevert(OrbitraTestOFT.NativeValueForbidden.selector);
        ep.deliver{value: 1}(oft, EID, PEER, 1, keccak256("g"), payload(ALICE, 5));
        require(address(oft).balance == 0, "native funds trapped");
        ep.deliver(oft, EID, PEER, 1, keccak256("g"), payload(ALICE, 5));
        require(oft.balanceOf(ALICE) == 5, "same message not deliverable without value");
    }

    /// An endpoint without code could be a key holder able to mint without backing.
    function testFuzzEndpointWithoutCodeRejected(address endpoint) external {
        VMO.assume(endpoint != address(0) && endpoint.code.length == 0 && endpoint != oft.SEPOLIA_ENDPOINT());
        VMO.assume(uint160(endpoint) > 0xffff);
        VMO.expectRevert(OrbitraTestOFT.InvalidEndpoint.selector);
        new OrbitraTestOFT(endpoint, address(this));
    }

    function testFuzzOnlyExactMessagesMint(bytes calldata message) external {
        bool valid = message.length == 40 && bytes12(message[0:12]) == 0 && bytes20(message[12:32]) != 0
            && bytes8(message[32:40]) != 0;
        try ep.deliver(oft, EID, PEER, 1, keccak256("g"), message) {
            require(valid, "malformed message minted");
        } catch {
            require(!valid, "valid message rejected");
            require(oft.totalSupply() == 0 && oft.lastNonce() == 0, "rejected message left state");
        }
    }

    function testFuzzExactAmountMinted(address to, uint64 amount) external {
        VMO.assume(to != address(0) && amount != 0);
        ep.deliver(oft, EID, PEER, 1, keccak256("g"), payload(to, amount));
        require(oft.balanceOf(to) == amount && oft.totalSupply() == amount, "minted other than sent");
    }

    function testFuzzWrongLengthRejected(uint8 length) external {
        VMO.assume(length != 40);
        bytes memory good = payload(ALICE, 5);
        bytes memory bad = new bytes(length);
        for (uint256 i; i < length && i < 40; i++) {
            bad[i] = good[i];
        }
        VMO.expectRevert(OrbitraTestOFT.ArbitraryDataForbidden.selector);
        ep.deliver(oft, EID, PEER, 1, keccak256("g"), bad);
    }

    function testFuzzForgedOriginRejected(address caller, uint32 eid, bytes32 sender) external {
        if (eid != EID || sender != PEER) {
            (bool ok,) = address(ep)
                .call(abi.encodeCall(ep.deliver, (oft, eid, sender, 1, keccak256("g"), payload(ALICE, 5))));
            require(!ok, "forged origin minted");
        }
        VMO.assume(caller != address(ep));
        VMO.prank(caller);
        VMO.expectRevert(OrbitraTestOFT.InvalidEndpoint.selector);
        oft.lzReceive(OrbitraTestOFT.Origin(EID, PEER, 1), keccak256("g"), payload(ALICE, 5), address(0), "");
    }
}

/// Models the Stellar lock box: only `lock` creates backing, and each locked message has one nonce and GUID.
contract OftHandler {
    struct Sent {
        address to;
        uint64 amount;
    }

    EndpointDouble private ep = new EndpointDouble();
    OrbitraTestOFT public oft;
    Sent[] private sent;
    mapping(uint256 => uint256) public deliveries;
    uint256 public locked;
    uint256 public delivered;
    bool public forged;

    constructor() {
        oft = new OrbitraTestOFT(address(ep), address(this));
        oft.setPeer(PEER);
    }

    function actor(uint256 i) public pure returns (address) {
        return address(uint160(0x1000 + i % 4));
    }

    function count() external view returns (uint256) {
        return sent.length;
    }

    function lock(uint256 to, uint64 amount) public {
        if (amount == 0) amount = 1;
        sent.push(Sent(actor(to), amount));
        locked += amount;
    }

    function deliver(uint256 i, uint256 value) external {
        if (sent.length == 0) return;
        i %= sent.length;
        value = value % 4 == 0 ? 1 : 0;
        VMO.deal(address(this), value);
        try ep.deliver{value: value}(oft, EID, PEER, uint64(i + 1), _guid(i), payload(sent[i].to, sent[i].amount)) {
            deliveries[i]++;
            delivered += sent[i].amount;
        } catch {}
    }

    /// Redelivers a settled message with a new GUID or a new nonce.
    function replay(uint256 i, bool freshGuid) external {
        if (sent.length == 0) return;
        i %= sent.length;
        if (deliveries[i] == 0) return;
        try ep.deliver(
            oft,
            EID,
            PEER,
            freshGuid ? uint64(i + 1) : type(uint64).max - uint64(i),
            freshGuid ? keccak256(abi.encode("fresh", i)) : _guid(i),
            payload(sent[i].to, sent[i].amount)
        ) {
            forged = true;
        } catch {}
    }

    function forge(uint32 eid, bytes32 sender, uint64 nonce, uint64 amount, uint8 kind) external {
        bytes32 guid = keccak256(abi.encode("forged", nonce));
        if (kind % 3 == 0) {
            VMO.prank(actor(kind));
            try oft.lzReceive(OrbitraTestOFT.Origin(EID, PEER, nonce), guid, payload(actor(0), amount), actor(0), "") {
                forged = true;
            } catch {}
            return;
        }
        if (kind % 3 == 1) (eid, sender) = (EID, sender == PEER ? bytes32(0) : sender);
        else (eid, sender) = (eid == EID ? 1 : eid, PEER);
        try ep.deliver(oft, eid, sender, nonce, guid, payload(actor(0), amount)) {
            forged = true;
        } catch {}
    }

    function transfer(uint256 from, uint256 to, uint256 value) external {
        value = _amount(from, value);
        VMO.prank(actor(from));
        try oft.transfer(actor(to), value) {} catch {}
    }

    function transferFrom(uint256 owner, uint256 spender, uint256 to, uint256 allowed, uint256 value) external {
        value = _amount(owner, value);
        allowed = _amount(owner, allowed);
        VMO.prank(actor(owner));
        oft.approve(actor(spender), allowed);
        VMO.prank(actor(spender));
        try oft.transferFrom(actor(owner), actor(to), value) {
            if (value > allowed) forged = true;
        } catch {}
    }

    /// Up to one more than the balance, so that both sides of the limit are used.
    function _amount(uint256 who, uint256 value) private view returns (uint256) {
        return value % (oft.balanceOf(actor(who)) + 2);
    }

    function _guid(uint256 i) private pure returns (bytes32) {
        return keccak256(abi.encode("guid", i));
    }
}

contract OftInvariantTest {
    OftHandler private h;
    OrbitraTestOFT private oft;

    function setUp() public {
        h = new OftHandler();
        oft = h.oft();
    }

    function targetContracts() external view returns (address[] memory t) {
        t = new address[](1);
        t[0] = address(h);
    }

    /// forge-config: default.invariant.runs = 256
    /// forge-config: default.invariant.depth = 120
    function invariant_supplyIsBacked() external view {
        require(!h.forged(), "unproven message or allowance accepted");
        require(oft.totalSupply() <= h.locked(), "supply exceeds backing");
        require(oft.totalSupply() == h.delivered(), "supply differs from delivered messages");
        for (uint256 i; i < h.count(); i++) {
            require(h.deliveries(i) <= 1, "message minted twice");
        }
        uint256 held;
        for (uint256 a; a < 4; a++) {
            held += oft.balanceOf(h.actor(a));
        }
        require(held == oft.totalSupply(), "balances differ from supply");
        require(address(oft).balance == 0, "native funds trapped");
    }

    function testHandlerMintsAndMoves() external {
        h.lock(0, 100);
        h.deliver(0, 1);
        h.replay(0, true);
        h.replay(0, false);
        h.transferFrom(0, 1, 2, 60, 40);
        require(oft.balanceOf(h.actor(2)) == 40 && oft.totalSupply() == 100, "handler did not reach outcomes");
        this.invariant_supplyIsBacked();
    }
}
