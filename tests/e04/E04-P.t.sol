// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {OrbitraTestOFT} from "../../contracts/external/rail-layerzero/OrbitraTestOFT.sol";

contract OftFoundationTest {
    function testFoundationReportsUnavailable() external {
        OrbitraTestOFT oft = new OrbitraTestOFT();
        (bool ok, bytes memory data) = address(oft).call(abi.encodeCall(oft.foundationStatus, ()));
        require(!ok && keccak256(data) == keccak256(abi.encodeWithSelector(OrbitraTestOFT.Unavailable.selector)));
    }
}
