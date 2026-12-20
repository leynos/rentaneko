Feature: Manage isolated simulations
  Scenario: Separate listeners
    Given two running simulators
    When one handle is dropped
    Then only the other simulator still serves requests

  Scenario: Reject unsafe binding
    Given a config requesting a non-loopback host
    When the runner starts
    Then it reports a versioned error and exits unsuccessfully

  Scenario: Inspect an ambiguous write
    Given a simulated failure after storage
    When a client posts one reply
    Then the log shows one write and the list shows one new reply
