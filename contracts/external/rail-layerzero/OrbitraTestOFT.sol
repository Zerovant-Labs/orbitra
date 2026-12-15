// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

contract OrbitraTestOFT {
    error Unavailable();

    function foundationStatus() external pure { revert Unavailable(); }
}
